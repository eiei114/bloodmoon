import Cocoa
// temp latency-test flipper: small non-activating panel at screen centre, flips grey level on a fixed period, logs flip times
let app = NSApplication.shared
app.setActivationPolicy(.accessory)
let args = CommandLine.arguments
let dur = args.count > 1 ? (Double(args[1]) ?? 30) : 30
let period = 0.137
let scr = NSScreen.main!.frame
let w: CGFloat = 320, h: CGFloat = 220
let panel = NSPanel(contentRect: NSRect(x: scr.midX - w/2, y: scr.midY - h/2, width: w, height: h), styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
panel.level = .screenSaver
panel.ignoresMouseEvents = true
panel.collectionBehavior = [.canJoinAllSpaces, .stationary]
panel.backgroundColor = NSColor(white: 0.2, alpha: 1)
panel.orderFrontRegardless()
let motion = args.count > 2 && args[2] == "motion"
let strip = NSPanel(contentRect: NSRect(x: scr.midX - w/2, y: scr.midY + h/2 + 4, width: w, height: 24), styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
strip.level = .screenSaver
strip.ignoresMouseEvents = true
if motion { strip.orderFrontRegardless() }
var tick = 0
var last = -1
let start = Date().timeIntervalSince1970
let timer = Timer(timeInterval: 0.001, repeats: true) { _ in
  let now = Date().timeIntervalSince1970
  if motion { tick += 1; if tick % 4 == 0 { strip.backgroundColor = NSColor(hue: CGFloat((tick / 4) % 50) / 50.0, saturation: 0.6, brightness: 0.7, alpha: 1); strip.display() } }
  let k = Int(floor(now / period))
  if k != last {
    last = k
    panel.backgroundColor = (k % 2 == 0) ? NSColor(white: 0.2, alpha: 1) : NSColor(white: 0.8, alpha: 1)
    panel.display()
    print(String(format: "%.4f %d", Date().timeIntervalSince1970, k % 2)); fflush(stdout)
  }
  if now - start > dur { exit(0) }
}
RunLoop.main.add(timer, forMode: .common)
app.run()
