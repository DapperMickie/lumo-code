// The hunt's desktop notifier on macOS. It runs inside "Lumo Code.app", so notifications carry
// the app's icon, and clicking one launches the app again to open the hunt's page.
//
//   lumo-notifier post <title> <subtitle> <body> <page.url file> <fragment to add>
//
// The page's port changes each time the hunt starts, so a click reads the file the running hunt
// keeps its URL in rather than a URL from when the notification was posted.
//
// It also opens proton-lumo:// links for `lumo mcp login`, whose sign-ins (Slack's) come back to
// one:
//
//   lumo-notifier claim <scheme>               make the app open them; prints the app that did
//   lumo-notifier restore <scheme> <bundle id>  hand them back
//
// A link carrying the state of a sign-in Lumo Code is waiting for is passed on to its local
// port; any other is Lumo Desktop's, and goes to it.

import AppKit
import UserNotifications

/// Keep in step with `app_link::dir` in lumo-mcp.
let waitingDir = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
    .appendingPathComponent("lumo-code/oauth-callbacks")
let lumoDesktop = "me.proton.lumo-app"

final class Notifier: NSObject, NSApplicationDelegate, UNUserNotificationCenterDelegate {
    let center = UNUserNotificationCenter.current()

    func application(_: NSApplication, open urls: [URL]) {
        guard let link = urls.first else { return }
        let parts = URLComponents(url: link, resolvingAgainstBaseURL: false)
        let state = parts?.queryItems?.first { $0.name == "state" }?.value ?? ""
        let valid = !state.isEmpty && state.count <= 256
            && state.allSatisfy { $0.isASCII && ($0.isLetter || $0.isNumber || $0 == "-" || $0 == "_") }
        let port = valid
            ? (try? String(contentsOf: waitingDir.appendingPathComponent(state), encoding: .utf8))
                .flatMap { UInt16($0.trimmingCharacters(in: .whitespacesAndNewlines)) }
            : nil
        if let port, let target = URL(string: "http://127.0.0.1:\(port)/callback?\(parts?.percentEncodedQuery ?? "")") {
            URLSession.shared.dataTask(with: target) { _, _, error in
                if let error { NSLog("lumo-notifier: couldn't reach the sign-in: %@", error.localizedDescription) }
                DispatchQueue.main.async { exit(0) }
            }.resume()
            return
        }
        guard let desktop = NSWorkspace.shared.urlForApplication(withBundleIdentifier: lumoDesktop) else {
            NSLog("lumo-notifier: no sign-in is waiting for %@ and Lumo Desktop isn't here", link.absoluteString)
            exit(0)
        }
        NSWorkspace.shared.open([link], withApplicationAt: desktop, configuration: NSWorkspace.OpenConfiguration()) { _, error in
            if let error { NSLog("lumo-notifier: couldn't pass the link to Lumo Desktop: %@", error.localizedDescription) }
            DispatchQueue.main.async { exit(0) }
        }
    }

    func applicationWillFinishLaunching(_: Notification) {
        // Set before launching ends, or the click that launched the app is lost.
        center.delegate = self
    }

    func applicationDidFinishLaunching(_: Notification) {
        let args = CommandLine.arguments
        if args.count >= 7, args[1] == "post" {
            let info = ["urlFile": args[5], "fragment": args[6]]
            post(title: args[2], subtitle: args[3], body: args[4], info: info)
        } else {
            // Launched by a click: the response arrives shortly, if at all.
            DispatchQueue.main.asyncAfter(deadline: .now() + 10) { exit(0) }
        }
    }

    func post(title: String, subtitle: String, body: String, info: [String: String]) {
        center.requestAuthorization(options: [.alert, .sound]) { granted, error in
            guard granted else {
                let why = error?.localizedDescription ?? "they're turned off"
                fail("macOS won't show Lumo Code's notifications (\(why)); allow them in System Settings > Notifications > Lumo Code")
            }
            let content = UNMutableNotificationContent()
            content.title = title
            content.subtitle = subtitle
            content.body = body
            content.sound = .default
            content.userInfo = info
            let request = UNNotificationRequest(identifier: UUID().uuidString, content: content, trigger: nil)
            self.center.add(request) { error in
                if let error {
                    fail("couldn't post the notification: \(error.localizedDescription)")
                }
                // Give the banner a moment: the app is in the foreground for macOS until it exits.
                DispatchQueue.main.asyncAfter(deadline: .now() + 1) { exit(0) }
            }
        }
    }

    func userNotificationCenter(
        _: UNUserNotificationCenter, willPresent _: UNNotification,
        withCompletionHandler done: @escaping (UNNotificationPresentationOptions) -> Void
    ) {
        done([.banner, .list, .sound])
    }

    func userNotificationCenter(
        _: UNUserNotificationCenter, didReceive response: UNNotificationResponse,
        withCompletionHandler done: @escaping () -> Void
    ) {
        let info = response.notification.request.content.userInfo
        done()
        guard response.actionIdentifier == UNNotificationDefaultActionIdentifier,
              let file = info["urlFile"] as? String, !file.isEmpty
        else {
            NSLog("lumo-notifier: %@ on a notification without a page", response.actionIdentifier)
            DispatchQueue.main.async { exit(0) }
            return
        }
        let page = (try? String(contentsOfFile: file, encoding: .utf8))?
            .trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        if !page.isEmpty, let url = URL(string: page + ((info["fragment"] as? String) ?? "")) {
            NSLog("lumo-notifier: opening the page from %@", file)
            NSWorkspace.shared.open(url)
            DispatchQueue.main.async { exit(0) }
        } else {
            NSLog("lumo-notifier: no page URL in %@", file)
            post(
                title: "Lumo Code",
                subtitle: response.notification.request.content.subtitle,
                body: "The hunt's page isn't running now. Start the hunt with `lumo hunt start`, or run `lumo hunt page`.",
                info: [:]
            )
        }
    }
}

func fail(_ message: String) -> Never {
    FileHandle.standardError.write((message + "\n").data(using: .utf8)!)
    exit(1)
}

let args = CommandLine.arguments
if args.count >= 3, args[1] == "claim" || args[1] == "restore" {
    let scheme = args[2] as CFString
    if args[1] == "claim" {
        let before = URL(string: "\(args[2])://")
            .flatMap { NSWorkspace.shared.urlForApplication(toOpen: $0) }
            .flatMap { Bundle(url: $0)?.bundleIdentifier }
        print(before ?? "")
    }
    let to = args[1] == "claim" ? Bundle.main.bundleIdentifier ?? "" : (args.count >= 4 ? args[3] : "")
    let status = LSSetDefaultHandlerForURLScheme(scheme, to as CFString)
    if status != noErr { fail("macOS wouldn't change the app for \(args[2]):// links (\(status))") }
    exit(0)
}

let app = NSApplication.shared
let notifier = Notifier()
app.delegate = notifier
app.run()
