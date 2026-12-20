// SPDX-License-Identifier: MIT OR Apache-2.0
package dev.lipos

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.pm.ApplicationInfo
import android.content.res.Configuration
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
import android.view.View
import android.view.ViewGroup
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
    private lateinit var imeView: LiposInputView
    private var clipboardManager: ClipboardManager? = null
    @Volatile
    private var cachedClipboardText: String? = null
    private val clipListener = ClipboardManager.OnPrimaryClipChangedListener {
        refreshClipboardCache()
    }
    private var lastInputType: Int = Int.MIN_VALUE
    private var lastImeOptions: Int = Int.MIN_VALUE
    private var lastFieldKey: Triple<Int, Int, Int>? = null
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
    fun liposShowIme(
        inputType: Int,
        imeOptions: Int,
        surrounding: String,
        selStart: Int,
        selEnd: Int,
        x: Float,
        y: Float,
        w: Float,
        h: Float,
    ) {
        runOnUiThread {
            val configChanged = inputType != lastInputType || imeOptions != lastImeOptions
            val fieldKey = Triple(inputType, imeOptions, y.toInt())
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
}
