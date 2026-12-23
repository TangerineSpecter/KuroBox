import XCTest
import WebKit
@testable import MacBridge

final class StorageTests: XCTestCase {
    @MainActor
    func testClearingCachePreservesPreferencesInIsolatedStore() async throws {
        _ = NSApplication.shared
        let config = WKWebViewConfiguration()
        config.websiteDataStore = .nonPersistent()
        let view = WKWebView(frame: .zero, configuration: config)
        let jar = view.configuration.websiteDataStore.httpCookieStore
        let cookie = try XCTUnwrap(HTTPCookie(properties: [
            .domain: "kurobox.example", .path: "/", .name: "fixture", .value: "kept"
        ]))
        await jar.setCookie(cookie)
        let before = await jar.allCookies()
        XCTAssertEqual(before.count, 1)
        for full in [false, true] {
            let finished = expectation(description: "WebKit cleanup")
            kuroClearSiteData(Unmanaged.passUnretained(view).toOpaque(), full,
                              Unmanaged.passRetained(finished).toOpaque()) { context in
                Unmanaged<XCTestExpectation>.fromOpaque(context).takeRetainedValue().fulfill()
            }
            await fulfillment(of: [finished], timeout: 10)
            let cookies = await jar.allCookies()
            XCTAssertEqual(cookies.count, full ? 0 : 1)
        }
    }
}
