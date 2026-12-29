// SPDX-License-Identifier: MIT OR Apache-2.0
package dev.lipos

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.pm.ApplicationInfo
import android.content.res.Configuration
import android.graphics.Rect as AndroidRect
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Looper
import android.os.VibrationEffect
import android.os.Vibrator
import android.provider.Settings
import android.text.Editable
import android.text.InputType
import android.text.Selection
import android.util.Log
import android.view.HapticFeedbackConstants
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup
import android.view.accessibility.AccessibilityEvent
import android.view.accessibility.AccessibilityManager
import android.view.accessibility.AccessibilityNodeInfo
import android.view.accessibility.AccessibilityNodeProvider
import android.view.inputmethod.BaseInputConnection
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import android.view.inputmethod.InputMethodManager
import android.widget.FrameLayout
import androidx.activity.OnBackPressedCallback
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsAnimationCompat
import androidx.core.view.WindowInsetsCompat
import com.google.androidgamesdk.GameActivity

/**
 * Thin Android Activity bridge connecting Lipos's pure-Rust `lipos-android`
 * crate to Android OS contracts: edge-to-edge WindowInsetsAnimation,
 * Vietnamese-capable InputConnection, synchronous Predictive Back, Material You
 * system appearance, deadlock-free Clipboard cache, Haptics, and logcat diagnostics.
 */
open class LiposActivity : GameActivity() {
    private data class FieldKey(
        val inputType: Int,
        val imeOptions: Int,
        val fieldId: Long,
    )

    private lateinit var imeView: LiposInputView
    private lateinit var a11yView: LiposAccessibilityView
    private var accessibilityManager: AccessibilityManager? = null
    private val a11yStateListener = AccessibilityManager.AccessibilityStateChangeListener { enabled ->
        nativeSetAccessibilityEnabled(enabled || (accessibilityManager?.isTouchExplorationEnabled == true))
    }
    private val touchExplorationListener =
        AccessibilityManager.TouchExplorationStateChangeListener { enabled ->
            nativeSetAccessibilityEnabled(enabled || (accessibilityManager?.isEnabled == true))
        }
    private var clipboardManager: ClipboardManager? = null
    @Volatile
    private var cachedClipboardText: String? = null
    private val clipListener = ClipboardManager.OnPrimaryClipChangedListener {
        refreshClipboardCache()
    }
    private var lastInputType: Int = Int.MIN_VALUE
    private var lastImeOptions: Int = Int.MIN_VALUE
    private var lastFieldKey: FieldKey? = null
    private var imeShown: Boolean = false

    private external fun nativeOnInsetsChanged(
        top: Int,
        right: Int,
        bottom: Int,
        left: Int,
        imeBottom: Int,
    )

    private external fun nativeOnImePreedit(text: String, cursorStart: Int, cursorEnd: Int)
    private external fun nativeOnImeCommit(text: String)
    private external fun nativeOnImeDeleteSurrounding(beforeUtf16: Int, afterUtf16: Int)
    private external fun nativeOnImeBackspace()
    private external fun nativeOnBackPressed(): Boolean
    private external fun nativeOnAppearanceChanged(
        dark: Boolean,
        accentArgb: Int,
        highContrast: Boolean,
        reducedMotion: Boolean,
        fontScale: Float,
    )
    private external fun nativeOnSmokeConfigured(smokeMs: Long)
    private external fun nativeSetAccessibilityEnabled(enabled: Boolean)
    private external fun nativeQueryAccessibilityNode(virtualId: Long): String?
    private external fun nativeHitTestAccessibilityNode(xPx: Float, yPx: Float): Int
    private external fun nativePerformAccessibilityAction(
        virtualId: Long,
        actionCode: Int,
        text: String?,
    ): Boolean

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        WindowCompat.setDecorFitsSystemWindows(window, false)
        clipboardManager = getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
        clipboardManager?.addPrimaryClipChangedListener(clipListener)
        refreshClipboardCache()

        // Only honor the `LIPOS_SMOKE` auto-exit hook in debuggable builds so
        // third-party apps cannot use the exported Activity as a release kill-switch.
        val isDebuggable = (applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE) != 0
        val smokeMs = if (isDebuggable) {
            intent?.getStringExtra("LIPOS_SMOKE")?.toLongOrNull() ?: 0L
        } else {
            0L
        }
        if (smokeMs > 0L) {
            nativeOnSmokeConfigured(smokeMs)
        }

        imeView = LiposInputView(this).apply {
            layoutParams = FrameLayout.LayoutParams(1, 1)
            isFocusable = true
            isFocusableInTouchMode = true
        }
        (window.decorView as? ViewGroup)?.addView(imeView)

        a11yView = LiposAccessibilityView(this).apply {
            layoutParams = FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT,
            )
            isClickable = false
            isFocusable = false
            importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_YES
        }
        (window.decorView as? ViewGroup)?.addView(a11yView)

        accessibilityManager = getSystemService(Context.ACCESSIBILITY_SERVICE) as? AccessibilityManager
        accessibilityManager?.let { am ->
            am.addAccessibilityStateChangeListener(a11yStateListener)
            am.addTouchExplorationStateChangeListener(touchExplorationListener)
            if (am.isEnabled || am.isTouchExplorationEnabled) {
                nativeSetAccessibilityEnabled(true)
            }
        }

        val root = window.decorView
        ViewCompat.setOnApplyWindowInsetsListener(root) { _, insets ->
            dispatchInsets(insets)
            insets
        }
        ViewCompat.setWindowInsetsAnimationCallback(
            root,
            object : WindowInsetsAnimationCompat.Callback(DISPATCH_MODE_CONTINUE_ON_SUBTREE) {
                override fun onProgress(
                    insets: WindowInsetsCompat,
                    running: MutableList<WindowInsetsAnimationCompat>,
                ): WindowInsetsCompat {
                    dispatchInsets(insets)
                    return insets
                }
            },
        )

        onBackPressedDispatcher.addCallback(
            this,
            object : OnBackPressedCallback(true) {
                override fun handleOnBackPressed() {
                    if (!nativeOnBackPressed()) {
                        isEnabled = false
                        onBackPressedDispatcher.onBackPressed()
                        isEnabled = true
                    }
                }
            },
        )
        pushAppearance(resources.configuration)
    }

    override fun onResume() {
        super.onResume()
        refreshClipboardCache()
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus) {
            refreshClipboardCache()
        }
    }

    override fun onDestroy() {
        accessibilityManager?.removeAccessibilityStateChangeListener(a11yStateListener)
        accessibilityManager?.removeTouchExplorationStateChangeListener(touchExplorationListener)
        clipboardManager?.removePrimaryClipChangedListener(clipListener)
        super.onDestroy()
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        pushAppearance(newConfig)
    }

    private fun refreshClipboardCache() {
        cachedClipboardText = try {
            val clip = clipboardManager?.primaryClip
            if (clip != null && clip.itemCount > 0) {
                clip.getItemAt(0).coerceToText(this)?.toString()
            } else {
                null
            }
        } catch (t: Throwable) {
            Log.w("Lipos", "clipboard refresh failed: ${t.message}")
            cachedClipboardText
        }
    }

    private fun dispatchInsets(insets: WindowInsetsCompat) {
        val safe = insets.getInsets(
            WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout(),
        )
        val ime = insets.getInsets(WindowInsetsCompat.Type.ime())
        nativeOnInsetsChanged(safe.top, safe.right, safe.bottom, safe.left, ime.bottom)
    }

    private fun pushAppearance(cfg: Configuration) {
        val dark = (cfg.uiMode and Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES
        val accent = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            getColor(android.R.color.system_accent1_600)
        } else {
            0
        }
        val animScale = Settings.Global.getFloat(
            contentResolver,
            Settings.Global.ANIMATOR_DURATION_SCALE,
            1.0f,
        )
        nativeOnAppearanceChanged(dark, accent, false, animScale == 0.0f, cfg.fontScale)
    }

    // ── Called from Rust `AndroidPlatform` via JNI ───────────────────────────

    @Suppress("unused")
    fun liposLog(msg: String) {
        Log.i("Lipos", msg)
    }

    @Suppress("unused")
    fun liposGetFilesDir(): String = filesDir.absolutePath

    @Suppress("unused")
    fun liposGetCacheDir(): String = cacheDir.absolutePath

    @Suppress("unused")
    fun liposGetClipboardText(): String? {
        // Never block the native thread waiting on `runOnUiThread`: Android's UI
        // thread may simultaneously be blocked inside `nativeOnBackPressed`.
        if (Looper.myLooper() == Looper.getMainLooper()) {
            refreshClipboardCache()
        }
        return cachedClipboardText
    }

    @Suppress("unused")
    fun liposSetClipboardText(text: String) {
        cachedClipboardText = text
        runOnUiThread {
            try {
                clipboardManager?.setPrimaryClip(ClipData.newPlainText("lipos", text))
            } catch (t: Throwable) {
                Log.w("Lipos", "clipboard write failed: ${t.message}")
            }
        }
    }

    @Suppress("unused")
    fun liposNotifyAccessibilityChanged() {
        runOnUiThread {
            a11yView.notifyContentChanged()
        }
    }

    @Suppress("unused")
    fun liposShowIme(
        inputType: Int,
        imeOptions: Int,
        surrounding: String,
        selStart: Int,
        selEnd: Int,
        @Suppress("UNUSED_PARAMETER") x: Float,
        @Suppress("UNUSED_PARAMETER") y: Float,
        @Suppress("UNUSED_PARAMETER") w: Float,
        @Suppress("UNUSED_PARAMETER") h: Float,
        fieldId: Long,
    ) {
        runOnUiThread {
            val configChanged = inputType != lastInputType || imeOptions != lastImeOptions
            val fieldKey = FieldKey(inputType, imeOptions, fieldId)
            val switchedField = fieldKey != lastFieldKey
            lastInputType = inputType
            lastImeOptions = imeOptions
            lastFieldKey = fieldKey

            val cs = BaseInputConnection.getComposingSpanStart(imeView.editableState)
            val ce = BaseInputConnection.getComposingSpanEnd(imeView.editableState)
            val composing = cs >= 0 && ce > cs
            val resetEditable = configChanged || switchedField ||
                (!composing && imeView.editableState.toString() != surrounding)
            imeView.configure(inputType, imeOptions, surrounding, selStart, selEnd, resetEditable)

            val imm = getSystemService(Context.INPUT_METHOD_SERVICE) as? InputMethodManager
            if (!imeView.hasFocus()) {
                imeView.requestFocus()
            }
            if (configChanged || switchedField) {
                // Restart input only on keyboard config or field switches so active
                // Vietnamese Telex/VNI and CJK composition survives keystrokes.
                imm?.restartInput(imeView)
            } else {
                val len = imeView.editableState.length
                val s = selStart.coerceIn(0, len)
                val e = selEnd.coerceIn(s, len)
                val compStart = if (composing) cs.coerceIn(0, len) else -1
                val compEnd = if (composing) ce.coerceIn(compStart, len) else -1
                imm?.updateSelection(imeView, s, e, compStart, compEnd)
            }
            if (!imeShown || configChanged || switchedField) {
                imm?.showSoftInput(imeView, InputMethodManager.SHOW_IMPLICIT)
                imeShown = true
            }
        }
    }

    @Suppress("unused")
    fun liposHideIme() {
        runOnUiThread {
            imeShown = false
            lastFieldKey = null
            lastInputType = Int.MIN_VALUE
            lastImeOptions = Int.MIN_VALUE
            val imm = getSystemService(Context.INPUT_METHOD_SERVICE) as? InputMethodManager
            imm?.hideSoftInputFromWindow(imeView.windowToken, 0)
        }
    }

    @Suppress("unused")
    fun liposHaptic(kind: Int) {
        runOnUiThread {
            val constant = when (kind) {
                0 -> HapticFeedbackConstants.CLOCK_TICK
                3 -> HapticFeedbackConstants.LONG_PRESS
                else -> HapticFeedbackConstants.VIRTUAL_KEY
            }
            window.decorView.performHapticFeedback(constant)
            if (kind == 3 && Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                try {
                    val vib = getSystemService(Context.VIBRATOR_SERVICE) as? Vibrator
                    vib?.vibrate(VibrationEffect.createOneShot(18, VibrationEffect.DEFAULT_AMPLITUDE))
                } catch (_: Throwable) {
                    // Permission-free performHapticFeedback already fired above.
                }
            }
        }
    }

    @Suppress("unused")
    fun liposOpenUrl(url: String): Boolean {
        return try {
            startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)))
            true
        } catch (t: Throwable) {
            Log.w("Lipos", "openUrl failed: ${t.message}")
            false
        }
    }

    private inner class LiposInputView(ctx: Context) : View(ctx) {
        private var inputTypeBits = InputType.TYPE_CLASS_TEXT
        private var imeOptionsBits = EditorInfo.IME_FLAG_NO_EXTRACT_UI
        val editableState: Editable = Editable.Factory.getInstance().newEditable("")

        fun configure(
            inputType: Int,
            imeOptions: Int,
            surrounding: String,
            selStart: Int,
            selEnd: Int,
            resetEditable: Boolean,
        ) {
            inputTypeBits = inputType
            imeOptionsBits = imeOptions
            if (resetEditable) {
                editableState.replace(0, editableState.length, surrounding)
                val s = selStart.coerceIn(0, editableState.length)
                val e = selEnd.coerceIn(s, editableState.length)
                Selection.setSelection(editableState, s, e)
            }
        }

        override fun onCheckIsTextEditor(): Boolean = true

        override fun onCreateInputConnection(outAttrs: EditorInfo): InputConnection {
            outAttrs.inputType = inputTypeBits
            outAttrs.imeOptions = imeOptionsBits
            outAttrs.initialSelStart = Selection.getSelectionStart(editableState).coerceAtLeast(0)
            outAttrs.initialSelEnd = Selection.getSelectionEnd(editableState).coerceAtLeast(0)
            return object : BaseInputConnection(this, true) {
                override fun getEditable(): Editable = editableState

                override fun setComposingText(text: CharSequence, newCursorPosition: Int): Boolean {
                    super.setComposingText(text, newCursorPosition)
                    val s = text.toString()
                    val cursorBytes = if (newCursorPosition <= 0) {
                        0
                    } else {
                        s.toByteArray(Charsets.UTF_8).size
                    }
                    nativeOnImePreedit(s, cursorBytes, cursorBytes)
                    return true
                }

                override fun finishComposingText(): Boolean {
                    val cs = BaseInputConnection.getComposingSpanStart(editableState)
                    val ce = BaseInputConnection.getComposingSpanEnd(editableState)
                    val committed = if (cs >= 0 && ce > cs && ce <= editableState.length) {
                        editableState.subSequence(cs, ce).toString()
                    } else {
                        null
                    }
                    super.finishComposingText()
                    if (!committed.isNullOrEmpty()) {
                        nativeOnImeCommit(committed)
                    } else {
                        nativeOnImePreedit("", 0, 0)
                    }
                    return true
                }

                override fun commitText(text: CharSequence, newCursorPosition: Int): Boolean {
                    super.commitText(text, newCursorPosition)
                    nativeOnImeCommit(text.toString())
                    return true
                }

                override fun deleteSurroundingText(beforeLength: Int, afterLength: Int): Boolean {
                    super.deleteSurroundingText(beforeLength, afterLength)
                    nativeOnImeDeleteSurrounding(beforeLength, afterLength)
                    return true
                }

                override fun sendKeyEvent(event: KeyEvent): Boolean {
                    if (event.action == KeyEvent.ACTION_DOWN) {
                        when (event.keyCode) {
                            KeyEvent.KEYCODE_DEL -> {
                                nativeOnImeBackspace()
                                return true
                            }
                            KeyEvent.KEYCODE_ENTER -> {
                                nativeOnImeCommit("\n")
                                return true
                            }
                        }
                    }
                    return super.sendKeyEvent(event)
                }
            }
        }
    }

    private inner class LiposAccessibilityView(ctx: Context) : View(ctx) {
        private var a11yFocusedId: Int = AccessibilityNodeProvider.HOST_VIEW_ID
        private var hoveredVirtualId: Int = AccessibilityNodeProvider.HOST_VIEW_ID

        fun notifyContentChanged() {
            sendA11yEvent(
                AccessibilityNodeProvider.HOST_VIEW_ID,
                AccessibilityEvent.TYPE_WINDOW_CONTENT_CHANGED,
            )
        }

        override fun dispatchHoverEvent(event: MotionEvent): Boolean {
            val am = accessibilityManager
            if (am == null || !am.isTouchExplorationEnabled) {
                return super.dispatchHoverEvent(event)
            }
            when (event.actionMasked) {
                MotionEvent.ACTION_HOVER_ENTER,
                MotionEvent.ACTION_HOVER_MOVE -> {
                    val hit = nativeHitTestAccessibilityNode(event.x, event.y)
                    updateHoveredVirtualView(hit)
                    return hit != AccessibilityNodeProvider.HOST_VIEW_ID
                }
                MotionEvent.ACTION_HOVER_EXIT -> {
                    val had = hoveredVirtualId != AccessibilityNodeProvider.HOST_VIEW_ID
                    updateHoveredVirtualView(AccessibilityNodeProvider.HOST_VIEW_ID)
                    return had
                }
            }
            return super.dispatchHoverEvent(event)
        }

        private fun updateHoveredVirtualView(nextId: Int) {
            if (hoveredVirtualId == nextId) return
            val prev = hoveredVirtualId
            hoveredVirtualId = nextId
            if (nextId != AccessibilityNodeProvider.HOST_VIEW_ID) {
                sendA11yEvent(nextId, AccessibilityEvent.TYPE_VIEW_HOVER_ENTER)
            }
            if (prev != AccessibilityNodeProvider.HOST_VIEW_ID) {
                sendA11yEvent(prev, AccessibilityEvent.TYPE_VIEW_HOVER_EXIT)
            }
        }

        private val provider = object : AccessibilityNodeProvider() {
            override fun createAccessibilityNodeInfo(virtualViewId: Int): AccessibilityNodeInfo? {
                val loc = IntArray(2)
                getLocationOnScreen(loc)
                if (virtualViewId == HOST_VIEW_ID) {
                    val host = AccessibilityNodeInfo.obtain(this@LiposAccessibilityView)
                    onInitializeAccessibilityNodeInfo(host)
                    host.packageName = context.packageName
                    host.className = "android.view.ViewGroup"
                    host.setBoundsInParent(AndroidRect(0, 0, width, height))
                    host.setBoundsInScreen(AndroidRect(loc[0], loc[1], loc[0] + width, loc[1] + height))
                    val rootPayload = nativeQueryAccessibilityNode(-1L)
                    if (rootPayload != null) {
                        val header = rootPayload.substringBefore('\n').split('\t')
                        val rootId = header.getOrNull(0)?.toIntOrNull()
                        if (rootId != null && rootId > 0) {
                            host.addChild(this@LiposAccessibilityView, rootId)
                        }
                    }
                    return host
                }

                if (virtualViewId < 1) return null
                val payload = nativeQueryAccessibilityNode(virtualViewId.toLong()) ?: return null
                val firstNl = payload.indexOf('\n')
                if (firstNl < 0) return null
                val secondNl = payload.indexOf('\n', firstNl + 1)
                if (secondNl < 0) return null
                val cols = payload.substring(0, firstNl).split('\t')
                if (cols.size < 9) return null
                val parentId = cols[1].toIntOrNull() ?: HOST_VIEW_ID
                val left = cols[2].toIntOrNull() ?: 0
                val top = cols[3].toIntOrNull() ?: 0
                val right = cols[4].toIntOrNull() ?: left
                val bottom = cols[5].toIntOrNull() ?: top
                val flags = cols[6].toIntOrNull() ?: 0
                val checked = cols[7].toIntOrNull() ?: -1
                val childrenCsv = cols[8]
                val className = payload.substring(firstNl + 1, secondNl)
                val text = payload.substring(secondNl + 1)

                val info = AccessibilityNodeInfo.obtain(this@LiposAccessibilityView, virtualViewId)
                info.packageName = context.packageName
                info.className = className
                info.setSource(this@LiposAccessibilityView, virtualViewId)
                if (parentId > 0) {
                    info.setParent(this@LiposAccessibilityView, parentId)
                } else {
                    info.setParent(this@LiposAccessibilityView)
                }
                info.setBoundsInParent(AndroidRect(left, top, right, bottom))
                info.setBoundsInScreen(
                    AndroidRect(loc[0] + left, loc[1] + top, loc[0] + right, loc[1] + bottom),
                )
                if (text.isNotEmpty()) {
                    info.text = text
                    info.contentDescription = text
                }
                val clickable = (flags and 1) != 0
                val focusable = (flags and 2) != 0
                val focused = (flags and 4) != 0
                val enabled = (flags and 8) != 0
                info.isClickable = clickable
                info.isFocusable = focusable
                info.isFocused = focused
                info.isEnabled = enabled
                info.isVisibleToUser = right > left && bottom > top
                info.isAccessibilityFocused = a11yFocusedId == virtualViewId
                if (checked >= 0) {
                    info.isCheckable = true
                    info.isChecked = checked == 1
                }
                if (clickable && enabled) {
                    info.addAction(AccessibilityNodeInfo.AccessibilityAction.ACTION_CLICK)
                }
                if (focusable) {
                    info.addAction(AccessibilityNodeInfo.AccessibilityAction.ACTION_FOCUS)
                }
                if (a11yFocusedId == virtualViewId) {
                    info.addAction(AccessibilityNodeInfo.AccessibilityAction.ACTION_CLEAR_ACCESSIBILITY_FOCUS)
                } else {
                    info.addAction(AccessibilityNodeInfo.AccessibilityAction.ACTION_ACCESSIBILITY_FOCUS)
                }
                if (className == "android.widget.EditText") {
                    info.isEditable = true
                    info.addAction(AccessibilityNodeInfo.AccessibilityAction.ACTION_SET_TEXT)
                }
                if (childrenCsv.isNotEmpty()) {
                    for (token in childrenCsv.split(',')) {
                        val cid = token.toIntOrNull() ?: continue
                        if (cid > 0) {
                            info.addChild(this@LiposAccessibilityView, cid)
                        }
                    }
                }
                return info
            }

            override fun findFocus(focus: Int): AccessibilityNodeInfo? {
                return when (focus) {
                    AccessibilityNodeInfo.FOCUS_ACCESSIBILITY -> {
                        if (a11yFocusedId > 0) createAccessibilityNodeInfo(a11yFocusedId) else null
                    }
                    AccessibilityNodeInfo.FOCUS_INPUT -> {
                        val focusedPayload = nativeQueryAccessibilityNode(Int.MAX_VALUE.toLong() + 1L)
                            ?: return null
                        val fid = focusedPayload.substringBefore('\t').toIntOrNull() ?: return null
                        if (fid > 0) createAccessibilityNodeInfo(fid) else null
                    }
                    else -> null
                }
            }

            override fun performAction(virtualViewId: Int, action: Int, arguments: Bundle?): Boolean {
                if (virtualViewId == HOST_VIEW_ID) {
                    return performAccessibilityAction(action, arguments)
                }
                return when (action) {
                    AccessibilityNodeInfo.ACTION_ACCESSIBILITY_FOCUS -> {
                        a11yFocusedId = virtualViewId
                        sendA11yEvent(virtualViewId, AccessibilityEvent.TYPE_VIEW_ACCESSIBILITY_FOCUSED)
                        true
                    }
                    AccessibilityNodeInfo.ACTION_CLEAR_ACCESSIBILITY_FOCUS -> {
                        if (a11yFocusedId == virtualViewId) {
                            a11yFocusedId = HOST_VIEW_ID
                        }
                        sendA11yEvent(
                            virtualViewId,
                            AccessibilityEvent.TYPE_VIEW_ACCESSIBILITY_FOCUS_CLEARED,
                        )
                        true
                    }
                    AccessibilityNodeInfo.ACTION_CLICK -> {
                        nativePerformAccessibilityAction(virtualViewId.toLong(), 0, null)
                    }
                    AccessibilityNodeInfo.ACTION_FOCUS -> {
                        nativePerformAccessibilityAction(virtualViewId.toLong(), 1, null)
                    }
                    AccessibilityNodeInfo.ACTION_SCROLL_FORWARD,
                    AccessibilityNodeInfo.ACTION_SCROLL_BACKWARD -> {
                        nativePerformAccessibilityAction(virtualViewId.toLong(), 2, null)
                    }
                    AccessibilityNodeInfo.ACTION_SET_TEXT -> {
                        val txt = arguments
                            ?.getCharSequence(AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE)
                            ?.toString()
                        nativePerformAccessibilityAction(virtualViewId.toLong(), 3, txt)
                    }
                    else -> false
                }
            }
        }

        private fun sendA11yEvent(virtualViewId: Int, eventType: Int) {
            val am = accessibilityManager ?: return
            if (!am.isEnabled) return
            val ev = AccessibilityEvent.obtain(eventType)
            ev.packageName = context.packageName
            ev.setSource(this, virtualViewId)
            parent?.requestSendAccessibilityEvent(this, ev)
        }

        override fun getAccessibilityNodeProvider(): AccessibilityNodeProvider = provider
    }
}
