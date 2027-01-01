// Menulis lagu yang sedang diputar sebagai satu baris JSON setiap kali berubah. Dimuat oleh perl dari
// src/now_playing.rs, karena macOS hanya memberikan informasinya kepada program bawaan Apple.
// Berhenti begitu stdin tertutup.

import Foundation

private let interval = 0.5
private let timeout = 2.0

private let mediaRemote = CFBundleCreate(
    nil, NSURL(fileURLWithPath: "/System/Library/PrivateFrameworks/MediaRemote.framework"))
private let queue = DispatchQueue(label: "now-playing")

private func function<F>(_ name: String, as type: F.Type) -> F? {
    CFBundleGetFunctionPointerForName(mediaRemote, name as CFString).map { unsafeBitCast($0, to: type) }
}

private typealias GetInfo = @convention(c) (
    DispatchQueue, @escaping @convention(block) (NSDictionary?) -> Void
) -> Void
private typealias GetPlaying = @convention(c) (
    DispatchQueue, @escaping @convention(block) (Bool) -> Void
) -> Void
private typealias GetClient = @convention(c) (
    DispatchQueue, @escaping @convention(block) (AnyObject?) -> Void
) -> Void
private typealias GetIdentifier = @convention(c) (AnyObject) -> Unmanaged<CFString>?

private let getInfo = function("MRMediaRemoteGetNowPlayingInfo", as: GetInfo.self)
private let getPlaying = function(
    "MRMediaRemoteGetNowPlayingApplicationIsPlaying", as: GetPlaying.self)
private let getClient = function("MRMediaRemoteGetNowPlayingClient", as: GetClient.self)
private let getIdentifier = function(
    "MRNowPlayingClientGetBundleIdentifier", as: GetIdentifier.self)
/// Browser memutar suaranya di proses lain, jadi aplikasi induknya yang dipakai.
private let getParent = function(
    "MRNowPlayingClientGetParentAppBundleIdentifier", as: GetIdentifier.self)

/// Menunggu jawaban yang datang lewat blok. `nil` bila terlalu lama.
private func wait<T>(_ ask: (@escaping (T) -> Void) -> Void) -> T? {
    let done = DispatchSemaphore(value: 0)
    var result: T?
    ask { value in
        result = value
        done.signal()
    }
    return done.wait(timeout: .now() + timeout) == .success ? result : nil
}

private func application() -> String {
    guard let getClient, let client = wait({ getClient(queue, $0) }) ?? nil else { return "" }
    let identifier = getParent?(client) ?? getIdentifier?(client)
    return (identifier?.takeUnretainedValue() as String?) ?? ""
}

@_cdecl("notch_tail_stream")
public func stream(_ perl: UnsafeRawPointer?, _ function: UnsafeRawPointer?) {
    guard let getInfo else { return }
    Thread.detachNewThread {
        while FileHandle.standardInput.availableData.count > 0 {}
        exit(0)
    }
    var written: NSDictionary?
    var artwork: Data?
    while true {
        // Tanpa jawaban, keadaan terakhir dipertahankan.
        if let answer: NSDictionary? = wait({ getInfo(queue, $0) }) {
            let info = answer ?? [:]
            func value<T>(_ name: String, _ fallback: T) -> T {
                info["kMRMediaRemoteNowPlayingInfo" + name] as? T ?? fallback
            }
            let playing = getPlaying.flatMap { ask in wait { ask(queue, $0) } }
            let rate = value("PlaybackRate", 0.0)
            var line: [String: Any] = [
                "app": application(),
                "title": value("Title", ""),
                "artist": value("Artist", ""),
                "album": value("Album", ""),
                "duration": value("Duration", 0.0),
                "elapsed": value("ElapsedTime", 0.0),
                "timestamp": value("Timestamp", Date(timeIntervalSince1970: 0)).timeIntervalSince1970,
                "rate": rate,
                "playing": playing ?? (rate > 0),
                "shuffle": value("ShuffleMode", 0),
                "repeat": value("RepeatMode", 0),
            ]
            // Siaran langsung melaporkan durasi tak hingga, yang tidak bisa ditulis sebagai JSON.
            for key in ["duration", "elapsed"] where !(line[key] as! Double).isFinite {
                line[key] = 0.0
            }
            let old = written
            let picture = info["kMRMediaRemoteNowPlayingInfoArtworkData"] as? Data
            let same = ["title", "artist", "album"].allSatisfy {
                old?[$0] as? String == line[$0] as? String
            }
            // Sampul sering datang belakangan, jadi untuk lagu yang sama sampul lama dipertahankan.
            let changed = picture != artwork && (picture != nil || !same)
            if changed || old != line as NSDictionary {
                written = line as NSDictionary
                if changed {
                    artwork = picture
                    line["artwork"] = picture?.base64EncodedString() ?? ""
                }
                if var data = try? JSONSerialization.data(withJSONObject: line) {
                    data.append(0x0A)
                    FileHandle.standardOutput.write(data)
                }
            }
        }
        Thread.sleep(forTimeInterval: interval)
    }
}
