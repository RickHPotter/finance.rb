import jsQR from "jsqr"

export const RECEIPT_REGIONS = Object.freeze([
  Object.freeze({ x: 0, y: 0, w: 1, h: 1, maxDim: 2400 }),
  Object.freeze({ x: 0, y: 0.45, w: 1, h: 0.55, maxDim: 2000 }),
  Object.freeze({ x: 0.15, y: 0.25, w: 0.7, h: 0.6, maxDim: 2000 }),
  Object.freeze({ x: 0, y: 0, w: 1, h: 0.55, maxDim: 2000 })
])

export const CAMERA_CENTER_REGION = Object.freeze({ x: 0.175, y: 0.175, w: 0.65, h: 0.65, maxDim: 1600 })

export function contrastStretchRgba(data) {
  let min = 255
  let max = 0
  const lums = new Uint8Array(data.length / 4)

  for (let i = 0, p = 0; i < data.length; i += 4, p += 1) {
    const lum = Math.round(0.299 * data[i] + 0.587 * data[i + 1] + 0.114 * data[i + 2])
    lums[p] = lum
    if (lum < min) min = lum
    if (lum > max) max = lum
  }

  const range = max - min
  if (range <= 10 || range >= 220) return null

  const stretched = new Uint8ClampedArray(data.length)
  for (let i = 0, p = 0; i < data.length; i += 4, p += 1) {
    const val = Math.round(((lums[p] - min) * 255) / range)
    stretched[i] = val
    stretched[i + 1] = val
    stretched[i + 2] = val
    stretched[i + 3] = data[i + 3]
  }
  return stretched
}

export function decodePixelsWithJsQr(pixels, { jsQrFn = jsQR, tryContrast = true } = {}) {
  const direct = jsQrFn(pixels.data, pixels.width, pixels.height, { inversionAttempts: "attemptBoth" })?.data
  if (direct) return direct

  if (!tryContrast) return null

  const stretched = contrastStretchRgba(pixels.data)
  if (!stretched) return null

  return jsQrFn(stretched, pixels.width, pixels.height, { inversionAttempts: "attemptBoth" })?.data || null
}

export function computeRegionCrop(width, height, region, defaultMaxDim = 2000) {
  const sx = Math.max(0, Math.floor(width * region.x))
  const sy = Math.max(0, Math.floor(height * region.y))
  const sw = Math.max(1, Math.min(width - sx, Math.round(width * region.w)))
  const sh = Math.max(1, Math.min(height - sy, Math.round(height * region.h)))
  const maxDim = region.maxDim || defaultMaxDim
  const scale = Math.min(1, maxDim / Math.max(sw, sh))

  return {
    sx,
    sy,
    sw,
    sh,
    dw: Math.max(1, Math.round(sw * scale)),
    dh: Math.max(1, Math.round(sh * scale))
  }
}

let cachedDetector = null
let detectorChecked = false

export async function detectWithBarcodeDetector(source, { Detector = globalThis.BarcodeDetector } = {}) {
  if (!Detector) return null

  try {
    if (!detectorChecked) {
      detectorChecked = true
      if (typeof Detector.getSupportedFormats === "function") {
        const formats = await Detector.getSupportedFormats()
        if (!formats.includes("qr_code")) return null
      }
      cachedDetector = new Detector({ formats: ["qr_code"] })
    }
    if (!cachedDetector) return null

    const barcodes = await cachedDetector.detect(source)
    return barcodes.find(code => code.rawValue)?.rawValue || null
  } catch {
    return null
  }
}

export async function decodeImageSource(
  source,
  width,
  height,
  { regions = RECEIPT_REGIONS, createCanvas = () => document.createElement("canvas") } = {}
) {
  const nativeMatch = await detectWithBarcodeDetector(source)
  if (nativeMatch) return nativeMatch

  const canvas = createCanvas()
  const context = canvas.getContext("2d", { willReadFrequently: true })

  for (const region of regions) {
    const { sx, sy, sw, sh, dw, dh } = computeRegionCrop(width, height, region)
    canvas.width = dw
    canvas.height = dh
    context.drawImage(source, sx, sy, sw, sh, 0, 0, dw, dh)
    const pixels = context.getImageData(0, 0, dw, dh)
    const decoded = decodePixelsWithJsQr(pixels, { tryContrast: true })
    if (decoded) return decoded
  }

  return null
}
