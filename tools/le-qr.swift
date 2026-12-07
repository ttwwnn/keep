// le-qr <imagem>: the text of the QR in an image, as a camera reads it (CoreImage). The Android e2e reads with it the
// QR the app draws for another device (tools/android-e2e.mjs, "aparelhos e servidores").
import CoreImage
import Foundation

guard CommandLine.arguments.count == 2,
      let imagem = CIImage(contentsOf: URL(fileURLWithPath: CommandLine.arguments[1])),
      let detector = CIDetector(ofType: CIDetectorTypeQRCode, context: nil, options: [CIDetectorAccuracy: CIDetectorAccuracyHigh]),
      let texto = detector.features(in: imagem).compactMap({ ($0 as? CIQRCodeFeature)?.messageString }).first
else {
    FileHandle.standardError.write(Data("nenhum QR na imagem\n".utf8))
    exit(1)
}
print(texto)
