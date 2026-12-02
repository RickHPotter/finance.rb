import assert from "node:assert/strict"
import test from "node:test"
import QRCode from "qrcode"

import {
  RECEIPT_REGIONS,
  computeRegionCrop,
  contrastStretchRgba,
  decodeImageSource,
  decodePixelsWithJsQr
} from "../../app/javascript/lib/qr_decoder.mjs"

function renderQrRgba(text, { dark = 0, light = 255, scale = 4 } = {}) {
  const qr = QRCode.create(text, { errorCorrectionLevel: "M" })
  const modules = qr.modules.size
  const margin = 4
  const size = (modules + margin * 2) * scale
  const data = new Uint8ClampedArray(size * size * 4)

  for (let y = 0; y < size; y += 1) {
    for (let x = 0; x < size; x += 1) {
      const mx = Math.floor(x / scale) - margin
      const my = Math.floor(y / scale) - margin
      const isDark = mx >= 0 && my >= 0 && mx < modules && my < modules && qr.modules.get(my, mx)
      const val = isDark ? dark : light
      const idx = (y * size + x) * 4
      data[idx] = val
      data[idx + 1] = val
      data[idx + 2] = val
      data[idx + 3] = 255
    }
  }

  return { data, width: size, height: size }
}

test("decodes a standard NFC-e QR code from RGBA pixels", () => {
  const url = "https://nfeweb.sefaz.go.gov.br/nfeweb/sites/nfce/danfeNFCe?p=52260301427744000150650010005752241062577988|2|1|1|8063029A08AC070E0D5C6DDB0891AC3F116830AC"
  const pixels = renderQrRgba(url)

  assert.equal(decodePixelsWithJsQr(pixels), url)
})

test("contrastStretchRgba expands low-contrast thermal paper luminance", () => {
  const url = "https://www.fazenda.pr.gov.br/nfce/qrcode?p=41140978393592000146651000000000031222222235|2|1|1|ABCDEF"
  const lowContrast = renderQrRgba(url, { dark: 130, light: 175 })
  const stretched = contrastStretchRgba(lowContrast.data)

  assert.ok(stretched)
  assert.equal(stretched[0], 255)
  assert.equal(decodePixelsWithJsQr({ data: stretched, width: lowContrast.width, height: lowContrast.height }, { tryContrast: false }), url)
})

test("computeRegionCrop preserves native pixels for bottom-half receipt crop", () => {
  const crop = computeRegionCrop(3024, 4032, RECEIPT_REGIONS[1])

  assert.equal(crop.sx, 0)
  assert.equal(crop.sy, Math.floor(4032 * 0.45))
  assert.equal(crop.sw, 3024)
  assert.equal(crop.sh, 2218)
  assert.equal(crop.dw, 2000)
  assert.equal(crop.dh, 1467)
})

test("decodeImageSource falls back through cropped regions until QR is found", async () => {
  const url = "https://www.fazenda.pr.gov.br/nfce/qrcode?p=41140978393592000146651000000000031222222235|2|1|1|ABCDEF"
  const qrPixels = renderQrRgba(url, { scale: 3 })
  const blankPixels = { data: new Uint8ClampedArray(100 * 100 * 4).fill(255), width: 100, height: 100 }
  let drawCount = 0

  const fakeCanvas = {
    width: 0,
    height: 0,
    getContext() {
      return {
        drawImage() { drawCount += 1 },
        getImageData() { return drawCount === 2 ? qrPixels : blankPixels }
      }
    }
  }

  const decoded = await decodeImageSource({}, 3024, 4032, { createCanvas: () => fakeCanvas })
  assert.equal(decoded, url)
  assert.equal(drawCount, 2)
})
