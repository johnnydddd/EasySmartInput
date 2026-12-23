import AppKit
import SwiftUI
import EasySmartInputBridge

@MainActor
struct ShortcutRecorder: NSViewRepresentable {
    var binding: ShortcutBinding?
    var onChange: (ShortcutBinding) -> Void
    var onError: (String) -> Void
    func makeNSView(context: Context) -> ShortcutRecorderButton { ShortcutRecorderButton() }
    func updateNSView(_ view: ShortcutRecorderButton, context: Context) {
        view.binding = binding
        view.onChange = onChange
        view.onError = onError
        view.refreshTitle()
    }
}

@MainActor
final class ShortcutRecorderButton: NSButton {
    var binding: ShortcutBinding?
    var onChange: ((ShortcutBinding) -> Void)?
    var onError: ((String) -> Void)?
    private var recording = false
    private var monitor: Any?
    private var resignObserver: NSObjectProtocol?
    override var acceptsFirstResponder: Bool { true }

    init() {
        super.init(frame: .zero)
        bezelStyle = .rounded
        target = self
        action = #selector(startRecording)
        setAccessibilityLabel("錄製快捷鍵")
        refreshTitle()
    }
    required init?(coder: NSCoder) { fatalError("init(coder:) is not supported") }
    func refreshTitle() { title = recording ? "按下快捷鍵…（Esc 取消）" : binding?.displayString ?? "錄製快捷鍵…" }
    @objc private func startRecording() {
        guard window?.isKeyWindow == true else { return }
        stopRecording()
        recording = true
        ShortcutRecordingState.begin()
        refreshTitle()
        window?.makeFirstResponder(self)
        monitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { [weak self] event in
            let consumed = MainActor.assumeIsolated { () -> Bool in
                guard let self, self.recording, self.window?.isKeyWindow == true,
                      event.window == nil || event.window === self.window else { return false }
                if event.keyCode == 53 { self.stopRecording(); return true }
                if event.isARepeat { return true }
                let binding = ShortcutBinding(event: event)
                if let error = binding.validationError { self.onError?(error); return true }
                self.stopRecording()
                self.onChange?(binding)
                return true
            }
            return consumed ? nil : event
        }
    }
    private func stopRecording() {
        if recording { ShortcutRecordingState.end() }
        if let monitor { NSEvent.removeMonitor(monitor) }
        monitor = nil
        recording = false
        refreshTitle()
    }
    override func resignFirstResponder() -> Bool { stopRecording(); return super.resignFirstResponder() }
    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        stopRecording()
        if let resignObserver { NotificationCenter.default.removeObserver(resignObserver) }
        resignObserver = nil
        if let window {
            resignObserver = NotificationCenter.default.addObserver(forName: NSWindow.didResignKeyNotification,
                object: window, queue: .main) { [weak self] _ in MainActor.assumeIsolated { self?.stopRecording() } }
        }
    }
    deinit {
        if recording { MainActor.assumeIsolated { ShortcutRecordingState.end() } }
        if let monitor { NSEvent.removeMonitor(monitor) }
        if let resignObserver { NotificationCenter.default.removeObserver(resignObserver) }
    }
}
