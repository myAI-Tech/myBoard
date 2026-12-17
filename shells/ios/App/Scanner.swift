// Scanner.swift: scan the QR code your computer shows, instead of typing its 6-digit code.
//
// Apple's VisionKit scanner does the work, on the phone: the camera runs only while this
// sheet is open, the scanner looks for QR codes and nothing else, and no picture is kept or
// sent. A code that isn't a myBoard pairing link (`readPairLink`, core/src/pairlink.rs) is
// ignored. Scanning only fills in the pairing sheet: you still tap Pair yourself.

import SwiftUI
import VisionKit

struct Scanner: UIViewControllerRepresentable {
    /// Called once, with the first myBoard pairing link seen.
    let found: (PairLink) -> Void

    /// Whether this device can scan (VisionKit needs a recent iPhone, and camera access).
    static var isAvailable: Bool { DataScannerViewController.isSupported }

    func makeUIViewController(context: Context) -> DataScannerViewController {
        let scanner = DataScannerViewController(
            recognizedDataTypes: [.barcode(symbologies: [.qr])],
            qualityLevel: .fast,
            isHighlightingEnabled: true
        )
        scanner.delegate = context.coordinator
        try? scanner.startScanning()
        return scanner
    }

    func updateUIViewController(_ scanner: DataScannerViewController, context: Context) {}

    static func dismantleUIViewController(_ scanner: DataScannerViewController, coordinator: Coordinator) {
        scanner.stopScanning() // the camera goes off with the sheet
    }

    func makeCoordinator() -> Coordinator { Coordinator(found: found) }

    final class Coordinator: NSObject, DataScannerViewControllerDelegate {
        let found: (PairLink) -> Void
        private var done = false

        init(found: @escaping (PairLink) -> Void) { self.found = found }

        func dataScanner(_ scanner: DataScannerViewController, didAdd items: [RecognizedItem], allItems: [RecognizedItem]) {
            for case .barcode(let code) in items {
                guard !done, let text = code.payloadStringValue, let link = readPairLink(text: text) else { continue }
                done = true
                scanner.stopScanning()
                found(link)
            }
        }
    }
}
