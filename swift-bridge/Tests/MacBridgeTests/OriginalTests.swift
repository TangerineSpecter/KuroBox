import XCTest
import Photos
@testable import MacBridge

final class OriginalTests: XCTestCase {
    func testLocalOnlyDoesNotDownloadOrUseDegradedData() {
        let result = requestFullPhoto(network: false, raw: false, progress: { _ in true }, start: { options, complete in
            XCTAssertEqual(options.version, .current)
            XCTAssertEqual(options.deliveryMode, .highQualityFormat)
            XCTAssertFalse(options.isNetworkAccessAllowed)
            complete(Data([1]), [PHImageResultIsInCloudKey: true, PHImageResultIsDegradedKey: true])
            return 42
        }, cancel: { _ in XCTFail() })
        XCTAssertEqual(result, .failure(.needsNetwork))
    }

    func testOriginalBytesAndProgress() {
        var fraction = 0.0
        let result = requestFullPhoto(network: true, raw: true, progress: { value in
            if value >= 0 { fraction = value }
            return true
        }, start: { options, complete in
            XCTAssertEqual(options.version, .original)
            XCTAssertTrue(options.isNetworkAccessAllowed)
            var stop: ObjCBool = false
            options.progressHandler?(0.45, nil, &stop, nil)
            XCTAssertFalse(stop.boolValue)
            complete(Data([2, 4, 6]), nil)
            return 21
        }, cancel: { _ in XCTFail() })
        XCTAssertEqual(fraction, 0.45)
        XCTAssertEqual(result, .success(Data([2, 4, 6])))
    }

    func testCancelAndLateCompletion() {
        var late: ((Data?, [AnyHashable: Any]?) -> Void)?
        var cancelled: PHImageRequestID?
        let result = requestFullPhoto(network: true, raw: false, progress: { _ in false }, start: { _, complete in
            late = complete
            return 93
        }, cancel: { cancelled = $0 })
        late?(Data([1]), nil)
        XCTAssertEqual(cancelled, 93)
        XCTAssertEqual(result, .failure(.cancelled))
    }

    func testErrorWithBytesIsNeverSaved() {
        let result = requestFullPhoto(network: true, raw: false, progress: { _ in true }, start: { _, complete in
            complete(Data([7]), [PHImageErrorKey: NSError(domain: "Test", code: 1)])
            return 0
        }, cancel: { _ in XCTFail() })
        XCTAssertEqual(result, .failure(.unavailable))
    }
}
