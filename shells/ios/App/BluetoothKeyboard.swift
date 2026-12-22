// BluetoothKeyboard.swift: the phone as an ordinary Bluetooth keyboard and mouse, for any
// computer, with nothing installed on it and no Wi-Fi.
//
// The phone offers the standard Bluetooth keyboard service ("HID over GATT"). The computer
// pairs with it from its own Bluetooth settings and its built-in driver does the rest. What to
// send comes from the core (`HidKeyboard`, core/src/hid.rs); this file is only the plumbing.
//
// Two things to know about iOS:
//
//   - It refuses the short form of the keyboard service's number ("1812") but takes the same
//     number written out in full. Apple's engineers say on the developer forums that apps
//     aren't meant to offer this service at all, so an iOS update or App Review could stop it
//     (docs/BLUETOOTH.md). If iOS refuses, the status says so and Wi-Fi still works.
//   - A Mac signed in to the same Apple Account hides the phone in its Bluetooth list. So the
//     phone can also open the connection itself (`NearbyComputers`, below).
//
// Privacy: this link is encrypted by Bluetooth's own pairing, not by myBoard's channel (a plain
// computer doesn't speak it). Every report needs an encrypted, paired link before the computer
// can listen, and what you type goes to one computer at a time (docs/PRIVACY.md).

import CoreBluetooth
import Foundation
import Observation
import UIKit

@Observable
final class BluetoothKeyboard: NSObject {
    enum State: Equatable {
        case off
        case starting
        /// Waiting for a computer to pair or come back.
        case waiting
        case connected
        /// Can't work, and why.
        case unavailable(String)
    }

    private(set) var state: State = .off { didSet { if state != oldValue { onChange?() } } }
    /// How many computers are connected. Only one of them gets what you type.
    private(set) var computerCount = 0
    /// Bluetooth mode is chosen (kept between launches).
    private(set) var isOn = false
    /// The kind of computer: decides scrolling direction and what swipes do.
    var kind: ComputerKind {
        didSet {
            UserDefaults.standard.set("\(kind)", forKey: Self.kindKey)
            letGo()
            keyboard = HidKeyboard(computer: kind)
        }
    }
    let nearby = NearbyComputers()

    /// Called when `state` changes (Connection.swift shows it as its own status).
    @ObservationIgnored var onChange: (() -> Void)?

    @ObservationIgnored private var manager: CBPeripheralManager?
    @ObservationIgnored private var keyboard: HidKeyboard
    @ObservationIgnored private var reports: [UInt8: CBMutableCharacteristic] = [:]
    /// The values the computer may read, besides the reports.
    @ObservationIgnored private var fixed: [CBMutableCharacteristic: Data] = [:]
    /// Which computers listen to which reports, in the order they connected.
    @ObservationIgnored private var listeners: [(central: CBCentral, reports: Set<ObjectIdentifier>)] = []
    /// The one computer that gets what you type.
    @ObservationIgnored private var active: UUID?
    @ObservationIgnored private var waking = false

    private static let onKey = "bluetoothMode"
    private static let kindKey = "bluetoothComputer"
    /// Whether Bluetooth mode was on when the app last ran.
    static var wasOn: Bool { UserDefaults.standard.bool(forKey: onKey) }

    override init() {
        let saved = UserDefaults.standard.string(forKey: Self.kindKey)
        let kind = [ComputerKind.mac, .windows, .linux].first { "\($0)" == saved } ?? .mac
        self.kind = kind
        keyboard = HidKeyboard(computer: kind)
        super.init()
        // Leaving the app must never leave a key held down on the computer.
        NotificationCenter.default.addObserver(forName: UIApplication.willResignActiveNotification, object: nil,
                                               queue: .main) { [weak self] _ in self?.letGo() }
    }

    // MARK: On and off

    /// The first time, iOS asks for permission to use Bluetooth.
    func start() {
        guard !isOn else { return }
        isOn = true
        UserDefaults.standard.set(true, forKey: Self.onKey)
        state = .starting
        manager = CBPeripheralManager(delegate: self, queue: .main)
    }

    func stop() {
        guard isOn else { return }
        letGo()
        isOn = false
        UserDefaults.standard.set(false, forKey: Self.onKey)
        nearby.stop()
        manager?.stopAdvertising()
        manager?.removeAllServices()
        manager?.delegate = nil
        manager = nil
        forgetListeners()
        state = .off
    }

    // MARK: Sending

    func send(_ event: Event) {
        guard state == .connected else { return }
        keyboard.push(event: event)
        pump()
    }

    /// Lets go of every key and button (pausing, leaving the app, switching computers).
    func letGo() {
        guard state == .connected else { return }
        keyboard.release()
        pump()
    }

    /// Two computers connected: type on the other one.
    func switchComputer() {
        guard listeners.count > 1, let now = listeners.firstIndex(where: { $0.central.identifier == active }) else { return }
        letGo()
        // Everything let go has really gone out? If Bluetooth is full, tap again: a key must
        // never stay held on the computer you leave.
        guard case .nothing = keyboard.next(now: ProcessInfo.processInfo.systemUptime) else { return }
        keyboard = HidKeyboard(computer: kind)
        active = listeners[(now + 1) % listeners.count].central.identifier
    }

    /// Sends what's waiting, until it's gone, early, or Bluetooth is full.
    private func pump() {
        guard let manager, let target = listeners.first(where: { $0.central.identifier == active })?.central else { return }
        while true {
            let now = ProcessInfo.processInfo.systemUptime
            switch keyboard.next(now: now) {
            case .nothing:
                return
            case .wait(let seconds):
                wake(in: seconds)
                return
            case .send(let id, let bytes):
                guard let report = reports[id] else { return }
                guard manager.updateValue(bytes, for: report, onSubscribedCentrals: [target]) else {
                    keyboard.busy()
                    return // iOS says when there's room: peripheralManagerIsReady
                }
                keyboard.sent(now: now)
            }
        }
    }

    private func wake(in seconds: Double) {
        guard !waking else { return }
        waking = true
        DispatchQueue.main.asyncAfter(deadline: .now() + seconds) { [weak self] in
            self?.waking = false
            self?.pump()
        }
    }

    // MARK: The keyboard service

    /// A standard Bluetooth number, written out in full (see the top of this file).
    private static func full(_ short: String) -> CBUUID {
        CBUUID(string: "0000\(short)-0000-1000-8000-00805F9B34FB")
    }
    private static let hidService = full("1812")

    private func addServices(to manager: CBPeripheralManager) {
        manager.removeAllServices()
        forgetListeners()
        fixed = [:]
        reports = [:]

        func readable(_ number: String, _ value: Data, also: CBCharacteristicProperties = [],
                      writable: Bool = false) -> CBMutableCharacteristic {
            let c = CBMutableCharacteristic(
                type: Self.full(number), properties: also.union(.read), value: nil,
                permissions: writable ? [.readEncryptionRequired, .writeEncryptionRequired] : .readEncryptionRequired)
            fixed[c] = value
            return c
        }

        // Who made this keyboard. Some computers look for it; iOS may keep it to itself, and the
        // keyboard is offered either way. The number is pid.codes' shared one for testing:
        // myBoard needs its own before a release (docs/BLUETOOTH.md).
        let maker = CBMutableService(type: Self.full("180A"), primary: true)
        maker.characteristics = [CBMutableCharacteristic(
            type: Self.full("2A50"), properties: .read,
            value: Data([0x02, 0x09, 0x12, 0x01, 0x00, 0x00, 0x01]), permissions: .readable)]
        manager.add(maker)

        let information = readable("2A4A", Data([0x11, 0x01, 0x00, 0x02])) // HID 1.11, any country
        let map = readable("2A4B", hidReportMap())
        let mode = readable("2A4E", Data([1]), also: .writeWithoutResponse, writable: true) // ordinary reports
        let control = CBMutableCharacteristic(type: Self.full("2A4C"), properties: .writeWithoutResponse,
                                              value: nil, permissions: .writeEncryptionRequired)
        for id in hidReportIds() {
            // "Encryption required" on both: no unpaired computer can read or listen.
            let r = CBMutableCharacteristic(type: Self.full("2A4D"), properties: [.read, .notifyEncryptionRequired],
                                            value: nil, permissions: .readEncryptionRequired)
            r.descriptors = [CBMutableDescriptor(type: Self.full("2908"), value: Data([id, 1]))] // 1: to the computer
            reports[id] = r
        }
        // The computer's lamps (Caps Lock). Part of a keyboard, so it's here; we don't use it yet.
        let lamps = readable("2A4D", Data([0]), also: [.write, .writeWithoutResponse], writable: true)
        lamps.descriptors = [CBMutableDescriptor(type: Self.full("2908"), value: Data([hidReportIds()[0], 2]))]

        let service = CBMutableService(type: Self.hidService, primary: true)
        service.characteristics = [information, map, mode, control] + hidReportIds().compactMap { reports[$0] } + [lamps]
        manager.add(service)
    }

    private func advertise() {
        guard let manager, manager.state == .poweredOn else { return }
        manager.stopAdvertising()
        // Connected: stop offering, so no other computer joins by itself.
        guard listeners.isEmpty else { return }
        manager.startAdvertising([CBAdvertisementDataLocalNameKey: "myBoard",
                                  CBAdvertisementDataServiceUUIDsKey: [CBUUID(string: "1812")]])
    }

    private func forgetListeners() {
        listeners = []
        listenersChanged()
    }

    private func listenersChanged() {
        computerCount = listeners.count
        // The first computer keeps the keyboard until it leaves: a second one never takes over.
        if !listeners.contains(where: { $0.central.identifier == active }) {
            active = listeners.first?.central.identifier
            keyboard = HidKeyboard(computer: kind) // nothing held or waiting carries over
        }
    }

    private func current(_ c: CBCharacteristic) -> Data? {
        if let id = reports.first(where: { $0.value === c })?.key {
            // What's held now is only for the computer that gets the typing; asking is harmless
            // for the others, so they're told nothing is held.
            return HidKeyboard(computer: kind).report(id: id)
        }
        return fixed.first { $0.key === c }?.value
    }
}

extension BluetoothKeyboard: CBPeripheralManagerDelegate {
    func peripheralManagerDidUpdateState(_ manager: CBPeripheralManager) {
        switch manager.state {
        case .poweredOn:
            state = .starting
            addServices(to: manager)
        case .poweredOff: lost("Bluetooth is off.")
        case .unauthorized: lost("Allow Bluetooth for myBoard in Settings.")
        case .unsupported: lost("This device can't be a Bluetooth keyboard.")
        default: break
        }
    }

    private func lost(_ why: String) {
        forgetListeners()
        state = .unavailable(why)
    }

    func peripheralManager(_ manager: CBPeripheralManager, didAdd service: CBService, error: Error?) {
        guard service.uuid == Self.hidService else { return } // the maker's note is optional
        if error != nil {
            return lost("This version of iOS won't let myBoard be a Bluetooth keyboard. Use Wi-Fi.")
        }
        state = .waiting
        advertise()
    }

    func peripheralManagerDidStartAdvertising(_ manager: CBPeripheralManager, error: Error?) {
        if error != nil, listeners.isEmpty { state = .unavailable("Couldn't start Bluetooth. Turn it off and on again.") }
    }

    func peripheralManager(_ manager: CBPeripheralManager, central: CBCentral, didSubscribeTo c: CBCharacteristic) {
        if let i = listeners.firstIndex(where: { $0.central.identifier == central.identifier }) {
            listeners[i].reports.insert(ObjectIdentifier(c))
        } else {
            listeners.append((central, [ObjectIdentifier(c)]))
            manager.setDesiredConnectionLatency(.low, for: central)
            manager.stopAdvertising()
            listenersChanged()
        }
        // Some computers wait for a first report before they listen to the rest.
        if let report = reports.values.first(where: { $0 === c }), let value = current(c) {
            manager.updateValue(value, for: report, onSubscribedCentrals: [central])
        }
        state = .connected
    }

    func peripheralManager(_ manager: CBPeripheralManager, central: CBCentral, didUnsubscribeFrom c: CBCharacteristic) {
        guard let i = listeners.firstIndex(where: { $0.central.identifier == central.identifier }) else { return }
        listeners[i].reports.remove(ObjectIdentifier(c))
        guard listeners[i].reports.isEmpty else { return }
        listeners.remove(at: i)
        listenersChanged()
        if listeners.isEmpty {
            state = .waiting
            advertise()
        }
    }

    func peripheralManagerIsReady(toUpdateSubscribers manager: CBPeripheralManager) { pump() }

    func peripheralManager(_ manager: CBPeripheralManager, didReceiveRead request: CBATTRequest) {
        guard let value = current(request.characteristic) else {
            return manager.respond(to: request, withResult: .readNotPermitted)
        }
        guard request.offset <= value.count else {
            return manager.respond(to: request, withResult: .invalidOffset)
        }
        request.value = value.subdata(in: request.offset..<value.count)
        manager.respond(to: request, withResult: .success)
    }

    /// Lamps, and "going to sleep" notes from the computer: accepted, nothing to do.
    func peripheralManager(_ manager: CBPeripheralManager, didReceiveWrite requests: [CBATTRequest]) {
        if let first = requests.first { manager.respond(to: first, withResult: .success) }
    }
}

/// Connects from the phone's side, for a computer that doesn't list the phone: a Mac or iPad on
/// the same Apple Account already knows this iPhone, so it leaves it out of its Bluetooth list.
/// Once linked, the computer finds the keyboard by itself.
@Observable
final class NearbyComputers: NSObject {
    struct Computer: Identifiable, Equatable {
        let id: UUID
        var name: String
    }

    private(set) var found: [Computer] = []
    private(set) var isLooking = false
    /// The one being connected, or connected.
    private(set) var chosen: UUID?

    @ObservationIgnored private var manager: CBCentralManager?
    @ObservationIgnored private var peripherals: [UUID: CBPeripheral] = [:]

    func look() {
        isLooking = true
        if let manager { scan(manager) } else { manager = CBCentralManager(delegate: self, queue: .main) }
    }

    func stopLooking() {
        isLooking = false
        if manager?.state == .poweredOn { manager?.stopScan() }
    }

    func connect(_ computer: Computer) {
        guard let manager, let p = peripherals[computer.id] else { return }
        if let old = chosen, old != computer.id, let was = peripherals[old] { manager.cancelPeripheralConnection(was) }
        chosen = computer.id
        manager.connect(p)
    }

    func stop() {
        stopLooking()
        if let id = chosen, let p = peripherals[id] { manager?.cancelPeripheralConnection(p) }
        chosen = nil
        found = []
        peripherals = [:]
        manager = nil
    }

    private func scan(_ manager: CBCentralManager) {
        guard isLooking, manager.state == .poweredOn else { return }
        manager.scanForPeripherals(withServices: nil)
    }
}

extension NearbyComputers: CBCentralManagerDelegate {
    func centralManagerDidUpdateState(_ manager: CBCentralManager) { scan(manager) }

    func centralManager(_ manager: CBCentralManager, didDiscover p: CBPeripheral,
                        advertisementData: [String: Any], rssi: NSNumber) {
        // Only things with a name: a list of numbers would help nobody.
        guard let name = p.name, !name.isEmpty, peripherals[p.identifier] == nil else { return }
        peripherals[p.identifier] = p
        found = (found + [Computer(id: p.identifier, name: name)]).sorted { $0.name < $1.name }
    }

    func centralManager(_ manager: CBCentralManager, didFailToConnect p: CBPeripheral, error: Error?) {
        if chosen == p.identifier { chosen = nil }
    }

    func centralManager(_ manager: CBCentralManager, didDisconnectPeripheral p: CBPeripheral, error: Error?) {
        // Asking again waits, without a time limit, for the computer to wake or come back.
        if chosen == p.identifier { manager.connect(p) }
    }
}
