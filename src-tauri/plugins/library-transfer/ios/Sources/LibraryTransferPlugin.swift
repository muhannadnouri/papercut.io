import Tauri
import UIKit

private struct ObserveArgs: Decodable { let onState: Channel }
private struct ExportPackageArgs: Decodable { let path: String }

@objc(LibraryTransferPlugin)
final class LibraryTransferPlugin: Plugin, UIDocumentPickerDelegate {
  private var observers: [NSObjectProtocol] = []
  private var exportInvoke: Invoke?

  /// Give the provider the archive itself so the picker owns overwrite and copy completion.
  @objc func exportPackage(_ invoke: Invoke) throws {
    let path = try invoke.parseArgs(ExportPackageArgs.self).path
    let source = URL(fileURLWithPath: path).resolvingSymlinksInPath()
    let cache = FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask).first
    let folder = source.deletingLastPathComponent().lastPathComponent
    let name = source.lastPathComponent
    let libraryArchive = folder.hasPrefix("library-transfer-ios-export-") && name == "papercut-library.papercut-library"
    let documentArchive = folder.hasPrefix("document-ios-export-") &&
      ["pdf-reading-copy.zip", "translation-and-original.zip"].contains(name)
    guard let cache, source.path.hasPrefix(cache.resolvingSymlinksInPath().path + "/"),
      libraryArchive || documentArchive
    else {
      invoke.reject("The staged export archive is unavailable")
      return
    }
    DispatchQueue.main.async {
      guard self.exportInvoke == nil, let presenter = self.manager.viewController,
        presenter.presentedViewController == nil
      else {
        invoke.reject("The export picker is unavailable")
        return
      }
      let picker = UIDocumentPickerViewController(forExporting: [source], asCopy: true)
      self.exportInvoke = invoke
      picker.delegate = self
      picker.modalPresentationStyle = .fullScreen
      presenter.present(picker, animated: true)
    }
  }

  func documentPicker(_ controller: UIDocumentPickerViewController, didPickDocumentsAt urls: [URL]) {
    finishExport(!urls.isEmpty)
  }

  func documentPickerWasCancelled(_ controller: UIDocumentPickerViewController) {
    finishExport(false)
  }

  private func finishExport(_ exported: Bool) {
    let invoke = exportInvoke
    exportInvoke = nil
    invoke?.resolve(["exported": exported])
  }

  @objc func observe(_ invoke: Invoke) throws {
    let channel = try invoke.parseArgs(ObserveArgs.self).onState
    observers.forEach { NotificationCenter.default.removeObserver($0) }
    // Resigning active also happens during permission prompts; it is not backgrounding.
    observers = [
      NotificationCenter.default.addObserver(forName: UIApplication.didEnterBackgroundNotification, object: nil, queue: .main) { _ in
        try? channel.send(true)
      },
      NotificationCenter.default.addObserver(forName: UIApplication.willEnterForegroundNotification, object: nil, queue: .main) { _ in
        try? channel.send(false)
      }
    ]
    try channel.send(UIApplication.shared.applicationState == .background)
    invoke.resolve()
  }

  deinit { observers.forEach { NotificationCenter.default.removeObserver($0) } }
}

@_cdecl("init_plugin_library_transfer")
func initPlugin() -> Plugin { LibraryTransferPlugin() }
