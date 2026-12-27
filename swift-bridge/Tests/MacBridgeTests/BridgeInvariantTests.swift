import XCTest
@testable import MacBridge

final class BridgeInvariantTests: XCTestCase {
    func testFastExifDateMatchesDateFormatterDifferential() {
        let formatter = DateFormatter()
        formatter.locale = Locale(identifier: "en_US_POSIX")
        formatter.timeZone = TimeZone.current

        var seed: UInt64 = 0x1234_5678_9ABC_DEF0
        func next() -> UInt64 {
            seed = seed &+ 0x9E37_79B9_7F4A_7C15
            var z = seed
            z = (z ^ (z >> 30)) &* 0xBF58_476D_1CE4_E5B9
            z = (z ^ (z >> 27)) &* 0x94D0_49BB_1331_11EB
            return z ^ (z >> 31)
        }

        for i in 0..<250 {
            let year = 1975 + Int(next() % 55)
            let month = 1 + Int(next() % 12)
            let isLeap = (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
            let maxDay = [31, isLeap ? 29 : 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][month - 1]
            let day = 1 + Int(next() % UInt64(maxDay))
            let hour = Int(next() % 24)
            let minute = Int(next() % 60)
            let second = Int(next() % 60)
            let sep = (i % 2 == 0) ? ":" : "-"
            let str = String(format: "%04d%@%02d%@%02d %02d:%02d:%02d", year, sep, month, sep, day, hour, minute, second)

            formatter.dateFormat = (i % 2 == 0) ? "yyyy:MM:dd HH:mm:ss" : "yyyy-MM-dd HH:mm:ss"
            let expected = formatter.date(from: str).map { Int64($0.timeIntervalSince1970) }
            let actual = parseExifDateString(str)
            XCTAssertEqual(actual, expected, "Mismatch for \(str)")
        }

        // Invalid inputs must return nil cleanly
        XCTAssertNil(parseExifDateString(""))
        XCTAssertNil(parseExifDateString("2025:02:29 12:00:00"))
        XCTAssertNil(parseExifDateString("2025:13:01 12:00:00"))
        XCTAssertNil(parseExifDateString("not-a-date"))
    }

    func testOriginalRequestConcurrentStoreAndSnapshotIsRaceFree() {
        let req = OriginalRequest()
        let group = DispatchGroup()
        let q = DispatchQueue.global(qos: .userInitiated)
        for i in 0..<200 {
            group.enter()
            q.async {
                let payload = Data(repeating: UInt8(i & 0xFF), count: 64)
                req.store(data: payload, cloud: (i % 2 == 0))
                let snap = req.snapshot()
                if let d = snap.data {
                    XCTAssertEqual(d.count, 64)
                }
                group.leave()
            }
        }
        XCTAssertEqual(group.wait(timeout: .now() + 5), .success)
        XCTAssertNotNil(req.snapshot().data)
    }

    func testSiglipNullPointersFailSafely() {
        XCTAssertNil(kuro_siglip_open(nil))
        XCTAssertNil(kuro_siglip_text_open(nil))
        kuro_siglip_close(nil)
        kuro_siglip_text_close(nil)
        XCTAssertFalse(kuro_siglip_encode(nil, nil, 0, nil))
        XCTAssertFalse(kuro_siglip_text_encode(nil, nil, 0, nil))
        XCTAssertFalse(kuroSaveCopy(nil, nil, 0))
    }
}
