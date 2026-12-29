// SPDX-License-Identifier: MIT OR Apache-2.0
// Thin iOS Swift shell hosting Lipos's pure-Rust `lipos-ios` engine over a
// `CAMetalLayer`-backed `UIView` with `UITextInput` marked-text composition
// (Vietnamese Telex & CJK), ref-counted thread-safe weak proxy (zero UAF and
// zero CADisplayLink retain cycle), ProMotion 120 Hz auto-pausing display link,
// SafeArea + Keyboard insets, and synchronous background suspend.

import UIKit
import QuartzCore

private final class LiposWeakProxy: NSObject {
    private let lock = NSLock()
    private weak var _view: LiposView?
    private var cachedClipboardUtf8: [UInt8] = []

    init(_ view: LiposView) {
        self._view = view
    }

    func detach() {
        lock.lock()
        _view = nil
        cachedClipboardUtf8 = []
        lock.unlock()
    }

    func view() -> LiposView? {
        lock.lock()
        let v = _view
        lock.unlock()
        return v
    }

    func setCachedClipboard(_ bytes: [UInt8]) {
        lock.lock()
        cachedClipboardUtf8 = bytes
        lock.unlock()
    }

    func takeCachedClipboard() -> [UInt8] {
        lock.lock()
        let bytes = cachedClipboardUtf8
        cachedClipboardUtf8 = []
        lock.unlock()
        return bytes
    }

    @objc func onDisplayLink() {
        view()?.onDisplayLink()
    }
}

private final class LiposTextPosition: UITextPosition {
    let offset: Int
    init(_ offset: Int) { self.offset = offset }
}

private final class LiposTextRange: UITextRange {
    let startPos: LiposTextPosition
    let endPos: LiposTextPosition
    init(_ start: Int, _ end: Int) {
        self.startPos = LiposTextPosition(start)
        self.endPos = LiposTextPosition(end)
    }
    override var start: UITextPosition { startPos }
    override var end: UITextPosition { endPos }
    override var isEmpty: Bool { startPos.offset == endPos.offset }
}

@objc(LiposSceneDelegate)
public final class LiposSceneDelegate: UIResponder, UIWindowSceneDelegate {
    public var window: UIWindow?
    private var liposView: LiposView?

    public func scene(
        _ scene: UIScene,
        willConnectTo session: UISceneSession,
        options connectionOptions: UIScene.ConnectionOptions
    ) {
        guard let windowScene = scene as? UIWindowScene else { return }
        let win = UIWindow(windowScene: windowScene)
        let vc = LiposViewController()
        self.liposView = vc.liposView
        win.rootViewController = vc
        win.makeKeyAndVisible()
        self.window = win
    }

    public func sceneDidBecomeActive(_ scene: UIScene) {
        liposView?.setLifecycle(0) // Resumed
    }

    public func sceneWillResignActive(_ scene: UIScene) {
        liposView?.setLifecycle(1) // Suspended (halts CADisplayLink & Metal synchronously)
    }

    public func sceneDidEnterBackground(_ scene: UIScene) {
        liposView?.setLifecycle(1)
    }
}

public final class LiposViewController: UIViewController {
    let liposView = LiposView()

    public override func loadView() {
        view = liposView
    }

    public override func didReceiveMemoryWarning() {
        super.didReceiveMemoryWarning()
        liposView.setLifecycle(2) // MemoryWarning
    }
}

public final class LiposView: UIView, UITextInput {
    #if targetEnvironment(simulator)
    public override class var layerClass: AnyClass { CALayer.self }
    #else
    public override class var layerClass: AnyClass { CAMetalLayer.self }
    #endif

    private var app: OpaquePointer?
    private var proxy: LiposWeakProxy?
    private var displayLink: CADisplayLink?
    private var wakeWorkItem: DispatchWorkItem?
    private var keyboardBottom: CGFloat = 0
    private var kbType: UIKeyboardType = .default
    private var retKey: UIReturnKeyType = .default
    private var autoCorrect: UITextAutocorrectionType = .default
    private var secureEntry: Bool = false
    private var imeVisible: Bool = false
    private var lastImeFieldId: UInt64 = 0
    private var markedTextBuffer: String = ""
    private var caretRectPoints: CGRect = CGRect(x: 0, y: 0, width: 1, height: 20)
    private var viewAttached: Bool = false

    public var hasText: Bool { true }
    public override var canBecomeFirstResponder: Bool { true }
    public var keyboardType: UIKeyboardType { kbType }
    public var returnKeyType: UIReturnKeyType { retKey }
    public var autocorrectionType: UITextAutocorrectionType { autoCorrect }
    public var isSecureTextEntry: Bool { secureEntry }

    // ── UITextInput conformance for Vietnamese Telex & CJK marked text ───────
    public var selectedTextRange: UITextRange? = LiposTextRange(0, 0)
    public var markedTextRange: UITextRange? {
        markedTextBuffer.isEmpty ? nil : LiposTextRange(0, markedTextBuffer.utf16.count)
    }
    public var markedTextStyle: [NSAttributedString.Key: Any]?
    public var beginningOfDocument: UITextPosition { LiposTextPosition(0) }
    public var endOfDocument: UITextPosition { LiposTextPosition(markedTextBuffer.utf16.count) }
    public weak var inputDelegate: UITextInputDelegate?
    public lazy var tokenizer: UITextInputTokenizer = UITextInputStringTokenizer(textInput: self)

    public override init(frame: CGRect) {
        super.init(frame: frame)
        isMultipleTouchEnabled = true
        contentScaleFactor = UIScreen.main.scale
        initEngine()
        NotificationCenter.default.addObserver(
            self,
            selector: #selector(keyboardWillChange(_:)),
            name: UIResponder.keyboardWillChangeFrameNotification,
            object: nil
        )
    }

    required init?(coder: NSCoder) { fatalError("init(coder:) not supported") }

    deinit {
        NotificationCenter.default.removeObserver(self)
        wakeWorkItem?.cancel()
        wakeWorkItem = nil
        proxy?.detach()
        displayLink?.invalidate()
        if let app = app {
            lipos_ios_detach_view(app)
            lipos_ios_destroy(app)
        }
    }

    private func initEngine() {
        let proxy = LiposWeakProxy(self)
        self.proxy = proxy
        // Rust owns +1 retain count on `proxy` until `release_user_data` runs
        // after both `LiposIosApp` and every background `App::channel` waker drop.
        let ctx = Unmanaged.passRetained(proxy).toOpaque()
        let cbs = LiposIosCallbacks(
            user_data: ctx,
            release_user_data: { raw in
                guard let raw = raw else { return }
                Unmanaged<LiposWeakProxy>.fromOpaque(raw).release()
            },
            set_clipboard_utf8: { _, ptr, len in
                guard let ptr = ptr else { return }
                let str = String(decoding: UnsafeBufferPointer(start: ptr, count: len), as: UTF8.self)
                if Thread.isMainThread {
                    UIPasteboard.general.string = str
                } else {
                    DispatchQueue.main.async { UIPasteboard.general.string = str }
                }
            },
            get_clipboard_utf8: { raw, outBuf, cap in
                guard let raw = raw else { return 0 }
                let proxy = Unmanaged<LiposWeakProxy>.fromOpaque(raw).takeUnretainedValue()
                if outBuf == nil || cap == 0 {
                    // Single UIPasteboard read cached for the immediate copy call.
                    let str: String? = Thread.isMainThread
                        ? UIPasteboard.general.string
                        : DispatchQueue.main.sync { UIPasteboard.general.string }
                    let bytes = Array((str ?? "").utf8)
                    let maxClipboardBytes = 4 * 1024 * 1024
                    if bytes.isEmpty || bytes.count > maxClipboardBytes {
                        proxy.setCachedClipboard([])
                        return 0
                    }
                    proxy.setCachedClipboard(bytes)
                    return bytes.count
                }
                let bytes = proxy.takeCachedClipboard()
                let n = min(bytes.count, cap)
                if let outBuf = outBuf, n > 0 {
                    outBuf.update(from: bytes, count: n)
                }
                return n
            },
            update_ime: { raw, visible, kb, ret, corr, sec, x, y, w, h, fieldId in
                guard let raw = raw else { return }
                let proxy = Unmanaged<LiposWeakProxy>.fromOpaque(raw).takeUnretainedValue()
                DispatchQueue.main.async {
                    proxy.view()?.applyIme(
                        visible: visible,
                        kb: kb,
                        ret: ret,
                        corr: corr,
                        sec: sec,
                        x: x,
                        y: y,
                        w: w,
                        h: h,
                        fieldId: fieldId
                    )
                }
            },
            haptic: { _, kind in
                DispatchQueue.main.async {
                    switch kind {
                    case 0: UISelectionFeedbackGenerator().selectionChanged()
                    case 1: UIImpactFeedbackGenerator(style: .light).impactOccurred()
                    case 2: UIImpactFeedbackGenerator(style: .medium).impactOccurred()
                    case 3: UIImpactFeedbackGenerator(style: .heavy).impactOccurred()
                    case 4: UINotificationFeedbackGenerator().notificationOccurred(.success)
                    case 5: UINotificationFeedbackGenerator().notificationOccurred(.warning)
                    default: UINotificationFeedbackGenerator().notificationOccurred(.error)
                    }
                }
            },
            open_url_utf8: { _, ptr, len in
                guard let ptr = ptr else { return false }
                let str = String(decoding: UnsafeBufferPointer(start: ptr, count: len), as: UTF8.self)
                guard let url = URL(string: str) else { return false }
                DispatchQueue.main.async { UIApplication.shared.open(url) }
                return true
            },
            request_frame: { raw in
                guard let raw = raw else { return }
                let proxy = Unmanaged<LiposWeakProxy>.fromOpaque(raw).takeUnretainedValue()
                // Never promote `proxy.view()` to a strong `LiposView` off the main
                // thread: if the main thread releases its last reference first,
                // `LiposView.deinit` and `lipos_ios_destroy` would run off-main.
                DispatchQueue.main.async {
                    proxy.view()?.wakeFrame()
                }
            }
        )
        self.app = lipos_ios_app_create(cbs)
        if let app = self.app {
            // Attach eagerly before the view enters a UIWindow or receives KVO
            // observers so `accesskit_ios::SubclassingAdapter` safely swizzles.
            let s = Float(contentScaleFactor)
            let w = UInt32(max(1.0, bounds.width * contentScaleFactor))
            let h = UInt32(max(1.0, bounds.height * contentScaleFactor))
            viewAttached = lipos_ios_attach_view(app, Unmanaged.passUnretained(self).toOpaque(), w, h, s)
        }
        let link = CADisplayLink(target: proxy, selector: #selector(LiposWeakProxy.onDisplayLink))
        if #available(iOS 15.0, *) {
            link.preferredFrameRateRange = CAFrameRateRange(minimum: 60, maximum: 120, preferred: 120)
        }
        link.add(to: .main, forMode: .common)
        self.displayLink = link
    }

    public override func didMoveToWindow() {
        super.didMoveToWindow()
        guard let app = app else { return }
        if window != nil {
            let s = Float(contentScaleFactor)
            let w = UInt32(max(1.0, bounds.width * contentScaleFactor))
            let h = UInt32(max(1.0, bounds.height * contentScaleFactor))
            if !viewAttached {
                viewAttached = lipos_ios_attach_view(app, Unmanaged.passUnretained(self).toOpaque(), w, h, s)
                if !viewAttached {
                    NSLog("Lipos: lipos_ios_attach_view failed")
                }
            } else {
                lipos_ios_resize(app, w, h, s)
            }
            pushAppearance()
            pushInsets()
            wakeFrame()
        } else {
            displayLink?.isPaused = true
            viewAttached = false
            lipos_ios_detach_view(app)
        }
    }

    public override func layoutSubviews() {
        super.layoutSubviews()
        guard let app = app, window != nil else { return }
        let s = Float(contentScaleFactor)
        lipos_ios_resize(app, UInt32(max(1.0, bounds.width * contentScaleFactor)), UInt32(max(1.0, bounds.height * contentScaleFactor)), s)
        pushInsets()
        wakeFrame()
    }

    public override func safeAreaInsetsDidChange() {
        super.safeAreaInsetsDidChange()
        pushInsets()
    }

    public override func traitCollectionDidChange(_ previousTraitCollection: UITraitCollection?) {
        super.traitCollectionDidChange(previousTraitCollection)
        pushAppearance()
    }

    public override func resignFirstResponder() -> Bool {
        imeVisible = false
        clearMarkedText()
        return super.resignFirstResponder()
    }

    private func clearMarkedText() {
        if !markedTextBuffer.isEmpty {
            markedTextBuffer = ""
            if let app = app {
                lipos_ios_ime_preedit(app, nil, 0, -1, -1)
            }
        }
    }

    func setLifecycle(_ phase: Int32) {
        if phase == 1 {
            wakeWorkItem?.cancel()
            wakeWorkItem = nil
            displayLink?.isPaused = true
        }
        if let app = app { lipos_ios_lifecycle(app, phase) }
        if phase == 0 { wakeFrame() }
    }

    func wakeFrame() {
        wakeWorkItem?.cancel()
        wakeWorkItem = nil
        displayLink?.isPaused = false
    }

    func onDisplayLink() {
        guard let app = app else { return }
        let next = lipos_ios_tick(app)
        if next == -2 {
            wakeWorkItem?.cancel()
            wakeWorkItem = nil
            displayLink?.invalidate()
            if ProcessInfo.processInfo.environment["LIPOS_SMOKE"] != nil {
                exit(0)
            }
            return
        }
        if next < 0 {
            wakeWorkItem?.cancel()
            wakeWorkItem = nil
            displayLink?.isPaused = true
        } else if next > 0 {
            // Sleep CADisplayLink until the next timer deadline instead of
            // waking at 120 Hz while idle (e.g. 500 ms caret blink).
            displayLink?.isPaused = true
            wakeWorkItem?.cancel()
            let item = DispatchWorkItem { [weak self] in
                self?.wakeFrame()
            }
            wakeWorkItem = item
            DispatchQueue.main.asyncAfter(
                deadline: .now() + .milliseconds(Int(next)),
                execute: item
            )
        }
    }

    private func pushInsets() {
        guard let app = app else { return }
        let s = safeAreaInsets
        lipos_ios_insets(app, Float(s.top), Float(s.right), Float(s.bottom), Float(s.left), Float(keyboardBottom))
        wakeFrame()
    }

    private func pushAppearance() {
        guard let app = app else { return }
        let dark = traitCollection.userInterfaceStyle == .dark
        let hc = traitCollection.accessibilityContrast == .high
        let reduced = UIAccessibility.isReduceMotionEnabled
        let scale = Float(UIFontMetrics.default.scaledValue(for: 16.0) / 16.0)
        var tintRgba: UInt32 = 0
        if let tint = tintColor?.resolvedColor(with: traitCollection) {
            var r: CGFloat = 0
            var g: CGFloat = 0
            var b: CGFloat = 0
            var a: CGFloat = 0
            if tint.getRed(&r, green: &g, blue: &b, alpha: &a) && a > 0 {
                let ri = UInt32(max(0, min(255, Int((r * 255.0).rounded()))))
                let gi = UInt32(max(0, min(255, Int((g * 255.0).rounded()))))
                let bi = UInt32(max(0, min(255, Int((b * 255.0).rounded()))))
                let ai = UInt32(max(0, min(255, Int((a * 255.0).rounded()))))
                tintRgba = (ri << 24) | (gi << 16) | (bi << 8) | ai
            }
        }
        lipos_ios_appearance(app, dark, tintRgba, hc, reduced, scale)
        wakeFrame()
    }

    @objc private func keyboardWillChange(_ note: Notification) {
        guard let window = self.window,
              let frame = note.userInfo?[UIResponder.keyboardFrameEndUserInfoKey] as? CGRect else { return }
        let local = convert(frame, from: window.screen.coordinateSpace)
        keyboardBottom = max(0, bounds.height - local.minY)
        pushInsets()
    }

    private func applyIme(
        visible: Bool,
        kb: Int32,
        ret: Int32,
        corr: Bool,
        sec: Bool,
        x: Float,
        y: Float,
        w: Float,
        h: Float,
        fieldId: UInt64
    ) {
        let s = max(contentScaleFactor, 1.0)
        let cw = max(1.0, CGFloat(w) / s)
        let ch = max(16.0, CGFloat(h) / s)
        caretRectPoints = CGRect(
            x: max(0.0, CGFloat(x) / s),
            y: max(0.0, CGFloat(y) / s),
            width: cw,
            height: ch
        )
        let nextKb = [
            UIKeyboardType.default, .default, .emailAddress, .numberPad,
            .decimalPad, .phonePad, .default, .URL, .webSearch,
        ][Int(max(0, min(8, kb)))]
        let nextRet = [
            UIReturnKeyType.default, .done, .go, .next, .search, .send,
        ][Int(max(0, min(5, ret)))]
        let nextCorr: UITextAutocorrectionType = corr ? .yes : .no
        let attrsChanged = nextKb != kbType || nextRet != retKey || nextCorr != autoCorrect || sec != secureEntry
        let switchedField = visible && fieldId != 0 && fieldId != lastImeFieldId
        kbType = nextKb
        retKey = nextRet
        autoCorrect = nextCorr
        secureEntry = sec
        if visible {
            if switchedField && isFirstResponder && !markedTextBuffer.isEmpty {
                inputDelegate?.textWillChange(self)
                inputDelegate?.selectionWillChange(self)
                markedTextBuffer = ""
                inputDelegate?.selectionDidChange(self)
                inputDelegate?.textDidChange(self)
            }
            lastImeFieldId = fieldId
            if !isFirstResponder {
                becomeFirstResponder()
            } else if attrsChanged {
                reloadInputViews()
            }
        } else if imeVisible || isFirstResponder {
            lastImeFieldId = 0
            clearMarkedText()
            resignFirstResponder()
        }
        imeVisible = visible
    }

    public func insertText(_ text: String) {
        guard let app = app else { return }
        markedTextBuffer = ""
        let bytes = Array(text.utf8)
        bytes.withUnsafeBufferPointer { buf in
            lipos_ios_ime_commit(app, buf.baseAddress, buf.count)
        }
        wakeFrame()
    }

    public func deleteBackward() {
        guard let app = app else { return }
        lipos_ios_ime_backspace(app)
        wakeFrame()
    }

    public func setMarkedText(_ markedText: String?, selectedRange: NSRange) {
        guard let app = app else { return }
        let s = markedText ?? ""
        markedTextBuffer = s
        let bytes = Array(s.utf8)
        let utf16 = s.utf16
        let startUtf16: Int
        let endUtf16: Int
        if selectedRange.location == NSNotFound || selectedRange.location < 0 {
            startUtf16 = utf16.count
            endUtf16 = utf16.count
        } else {
            startUtf16 = min(utf16.count, selectedRange.location)
            let clampedLen = max(0, min(utf16.count - startUtf16, selectedRange.length))
            endUtf16 = startUtf16 + clampedLen
        }
        let alignScalar: (String.UTF16View.Index) -> String.UnicodeScalarView.Index = { idx in
            if let exact = idx.samePosition(in: s.unicodeScalars) {
                return exact
            }
            if idx > utf16.startIndex,
               let prev = utf16.index(before: idx).samePosition(in: s.unicodeScalars)
            {
                return prev
            }
            return s.unicodeScalars.startIndex
        }
        let startIdx = alignScalar(utf16.index(utf16.startIndex, offsetBy: startUtf16))
        let endIdx = alignScalar(utf16.index(utf16.startIndex, offsetBy: endUtf16))
        let startBytes = Int32(s.utf8.distance(from: s.utf8.startIndex, to: startIdx))
        let endBytes = Int32(s.utf8.distance(from: s.utf8.startIndex, to: endIdx))
        bytes.withUnsafeBufferPointer { buf in
            lipos_ios_ime_preedit(app, buf.baseAddress, buf.count, startBytes, endBytes)
        }
        wakeFrame()
    }

    public func unmarkText() {
        guard let app = app else { return }
        if !markedTextBuffer.isEmpty {
            let committed = markedTextBuffer
            markedTextBuffer = ""
            let bytes = Array(committed.utf8)
            bytes.withUnsafeBufferPointer { buf in
                lipos_ios_ime_commit(app, buf.baseAddress, buf.count)
            }
        } else {
            lipos_ios_ime_preedit(app, nil, 0, -1, -1)
        }
        wakeFrame()
    }

    public func text(in range: UITextRange) -> String? { markedTextBuffer }
    public func replace(_ range: UITextRange, withText text: String) { insertText(text) }
    public func textRange(from fromPosition: UITextPosition, to toPosition: UITextPosition) -> UITextRange? {
        guard let a = fromPosition as? LiposTextPosition, let b = toPosition as? LiposTextPosition else { return nil }
        return LiposTextRange(min(a.offset, b.offset), max(a.offset, b.offset))
    }
    public func position(from position: UITextPosition, offset: Int) -> UITextPosition? {
        guard let p = position as? LiposTextPosition else { return nil }
        return LiposTextPosition(max(0, p.offset + offset))
    }
    public func position(from position: UITextPosition, in direction: UITextLayoutDirection, offset: Int) -> UITextPosition? {
        self.position(from: position, offset: direction == .left ? -offset : offset)
    }
    public func compare(_ position: UITextPosition, to other: UITextPosition) -> ComparisonResult {
        guard let a = position as? LiposTextPosition, let b = other as? LiposTextPosition else { return .orderedSame }
        if a.offset < b.offset { return .orderedAscending }
        if a.offset > b.offset { return .orderedDescending }
        return .orderedSame
    }
    public func offset(from: UITextPosition, to toPosition: UITextPosition) -> Int {
        guard let a = from as? LiposTextPosition, let b = toPosition as? LiposTextPosition else { return 0 }
        return b.offset - a.offset
    }
    public func position(within range: UITextRange, farthestIn direction: UITextLayoutDirection) -> UITextPosition? {
        direction == .left ? range.start : range.end
    }
    public func characterRange(byExtending position: UITextPosition, in direction: UITextLayoutDirection) -> UITextRange? {
        LiposTextRange(0, markedTextBuffer.utf16.count)
    }
    public func baseWritingDirection(for position: UITextPosition, in direction: UITextStorageDirection) -> NSWritingDirection { .natural }
    public func setBaseWritingDirection(_ writingDirection: NSWritingDirection, for range: UITextRange) {}
    public func firstRect(for range: UITextRange) -> CGRect { caretRectPoints }
    public func caretRect(for position: UITextPosition) -> CGRect { caretRectPoints }
    public func selectionRects(for range: UITextRange) -> [UITextSelectionRect] { [] }
    public func closestPosition(to point: CGPoint) -> UITextPosition? { beginningOfDocument }
    public func closestPosition(to point: CGPoint, within range: UITextRange) -> UITextPosition? { range.start }
    public func characterRange(at point: CGPoint) -> UITextRange? { selectedTextRange }

    private func sendTouches(_ touches: Set<UITouch>, phase: Int32) {
        guard let app = app else { return }
        let s = contentScaleFactor
        for t in touches {
            let p = t.location(in: self)
            let id = UInt64(UInt(bitPattern: Unmanaged.passUnretained(t).toOpaque()))
            lipos_ios_touch(app, phase, id, Float(p.x * s), Float(p.y * s))
        }
        wakeFrame()
    }

    public override func touchesBegan(_ t: Set<UITouch>, with e: UIEvent?) { sendTouches(t, phase: 0) }
    public override func touchesMoved(_ t: Set<UITouch>, with e: UIEvent?) { sendTouches(t, phase: 1) }
    public override func touchesEnded(_ t: Set<UITouch>, with e: UIEvent?) { sendTouches(t, phase: 2) }
    public override func touchesCancelled(_ t: Set<UITouch>, with e: UIEvent?) { sendTouches(t, phase: 3) }
}
