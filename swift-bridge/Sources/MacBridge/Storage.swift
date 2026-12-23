import WebKit

// Use the calling webview's store. Ordinary cleanup keeps localStorage and preferences.
@_cdecl("kuro_clear_site_data")
public func kuroClearSiteData(_ pointer: UnsafeMutableRawPointer, _ full: Bool,
                              _ context: UnsafeMutableRawPointer,
                              _ done: @escaping @convention(c) (UnsafeMutableRawPointer) -> Void) {
    MainActor.assumeIsolated {
        let view = Unmanaged<WKWebView>.fromOpaque(pointer).takeUnretainedValue()
        let types = full ? WKWebsiteDataStore.allWebsiteDataTypes() :
            Set([WKWebsiteDataTypeDiskCache, WKWebsiteDataTypeMemoryCache])
        view.configuration.websiteDataStore.removeData(ofTypes: types, modifiedSince: .distantPast) {
            done(context)
        }
    }
}
