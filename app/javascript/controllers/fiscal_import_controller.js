import { Controller } from "@hotwired/stimulus"
import { DirectUpload } from "@rails/activestorage"
import { _applyMask } from "../utils/mask.js"
import {
  CAMERA_CENTER_REGION,
  computeRegionCrop,
  decodeImageSource,
  decodePixelsWithJsQr,
  detectWithBarcodeDetector
} from "../lib/qr_decoder.mjs"

const PENDING_DRAFT_KEY = "pendingFiscalReceiptImport"

export default class extends Controller {
  static targets = [
    "file", "fileName", "importButton", "source", "state", "button",
    "status", "cameraPanel", "video", "continueButton", "saveDraftButton",
    "sourceBadge", "fieldConfidences", "sourceComparisonContainer", "sourceComparisonList",
    "differenceGateContainer", "differenceAck", "differenceGateLabel"
  ]
  static values = {
    url: String,
    draftsUrl: String,
    reviewMessage: String,
    messages: Object,
    transactionUrl: String,
    transactionType: String,
    directUploadUrl: String,
    pendingDraft: Object,
    pendingDraftId: String,
    freightLabel: String
  }

  connect() {
    this.observeModalVisibility()
    if (this.hasStateTarget) this.stateChanged()
    this.recalculatedHandler = (event) => this.handleCompositeRecalculated(event)
    this.element.addEventListener("composite-transaction:recalculated", this.recalculatedHandler)
    requestAnimationFrame(() => this.applyPendingDraft())
  }

  disconnect() {
    this.modalObserver?.disconnect()
    this.element.removeEventListener("composite-transaction:recalculated", this.recalculatedHandler)
    this.stopCamera()
  }

  observeModalVisibility() {
    const modal = this.element.closest('[role="dialog"]')
    if (!modal) return

    this.modalObserver = new MutationObserver(() => {
      if (modal.classList.contains("hidden")) this.stopCamera()
    })
    this.modalObserver.observe(modal, { attributes: true, attributeFilter: ["class"] })
  }

  async startCamera() {
    if (this.cameraOpening || this.cameraStream) return

    if (!navigator.mediaDevices?.getUserMedia) {
      this.showStatus(this.message("camera_https"), true)
      return
    }

    this.cameraOpening = true
    try {
      const stream = await navigator.mediaDevices.getUserMedia({
        audio: false,
        video: { facingMode: { ideal: "environment" }, width: { ideal: 1920 }, height: { ideal: 1080 } }
      })
      const [videoTrack] = stream.getVideoTracks()
      if (videoTrack?.applyConstraints) {
        videoTrack.applyConstraints({ advanced: [{ focusMode: "continuous" }] }).catch(() => {})
      }
      if (!this.element.isConnected) {
        stream.getTracks().forEach(track => track.stop())
        return
      }

      this.cameraStream = stream
      this.cameraFrameCount = 0
      this.cameraPanelTarget.hidden = false
      this.cameraPanelTarget.classList.remove("hidden")
      this.videoTarget.srcObject = this.cameraStream
      await this.videoTarget.play()
      this.showStatus(this.message("camera_point"))
      this.scanCameraFrame()
    } catch (error) {
      this.stopCamera()
      const message = error.name === "NotAllowedError"
        ? this.message("camera_denied")
        : this.message("camera_failed")
      this.showStatus(message, true)
    } finally {
      this.cameraOpening = false
    }
  }

  stopCamera() {
    if (this.cameraFrame) cancelAnimationFrame(this.cameraFrame)
    this.cameraFrame = null
    this.cameraStream?.getTracks().forEach(track => track.stop())
    this.cameraStream = null
    if (this.hasVideoTarget) this.videoTarget.srcObject = null
    if (this.hasCameraPanelTarget) this.cameraPanelTarget.hidden = true
    if (this.hasCameraPanelTarget) this.cameraPanelTarget.classList.add("hidden")
  }

  async scanCameraFrame() {
    if (!this.cameraStream) return

    const video = this.videoTarget
    if (video.readyState >= HTMLMediaElement.HAVE_CURRENT_DATA && video.videoWidth > 0 && video.videoHeight > 0) {
      this.cameraFrameCount = (this.cameraFrameCount || 0) + 1
      const scale = Math.min(1, 1920 / Math.max(video.videoWidth, video.videoHeight))
      const canvas = this.cameraCanvas || (this.cameraCanvas = document.createElement("canvas"))
      canvas.width = Math.max(1, Math.round(video.videoWidth * scale))
      canvas.height = Math.max(1, Math.round(video.videoHeight * scale))
      const context = canvas.getContext("2d", { willReadFrequently: true })
      context.drawImage(video, 0, 0, canvas.width, canvas.height)

      let source = await detectWithBarcodeDetector(canvas)
      if (!source) {
        const pixels = context.getImageData(0, 0, canvas.width, canvas.height)
        source = decodePixelsWithJsQr(pixels, { tryContrast: this.cameraFrameCount % 3 === 0 })
      }
      if (!source && this.cameraFrameCount % 3 === 0) {
        const cropCanvas = this.cameraCropCanvas || (this.cameraCropCanvas = document.createElement("canvas"))
        const { sx, sy, sw, sh, dw, dh } = computeRegionCrop(video.videoWidth, video.videoHeight, CAMERA_CENTER_REGION)
        cropCanvas.width = dw
        cropCanvas.height = dh
        const cropContext = cropCanvas.getContext("2d", { willReadFrequently: true })
        cropContext.drawImage(video, sx, sy, sw, sh, 0, 0, dw, dh)
        const cropPixels = cropContext.getImageData(0, 0, dw, dh)
        source = decodePixelsWithJsQr(cropPixels, { tryContrast: true })
      }
      if (source) {
        const blob = await new Promise(resolve => canvas.toBlob(resolve, "image/jpeg", 0.9))
        const file = blob ? new File([blob], "fiscal-receipt-camera.jpg", { type: "image/jpeg", lastModified: Date.now() }) : null
        this.stopCamera()
        this.showStatus(this.message("qr_found"))
        this.performImport({ source, file, cameraCapture: true })
        return
      }
    }

    this.cameraFrame = requestAnimationFrame(() => this.scanCameraFrame())
  }

  async importFile() {
    const file = this.fileTarget.files[0]
    if (!file) {
      this.showStatus(this.message("choose_file"), true)
      return
    }

    if (file.size > 10 * 1024 * 1024) {
      this.showStatus(this.message("file_too_large"), true)
      return
    }

    if (file.type.startsWith("image/") || /\.(jpe?g|png|heic)$/i.test(file.name)) {
      try {
        this.showStatus(this.message("reading_qr"))
        const source = await this.readImageQr(file)
        if (!source) throw new Error(this.message("qr_not_found"))
        await this.performImport({ file, source })
      } catch {
        await this.performImport({ file })
      }
      return
    }

    this.performImport({ file })
  }

  fileChosen() {
    const file = this.fileTarget.files[0]
    this.fileNameTarget.textContent = file?.name || this.fileNameTarget.dataset.emptyText
    this.importButtonTarget.disabled = !file
  }

  lookup() {
    const source = this.sourceTarget.value.trim()
    if (!source) {
      this.showStatus(this.message("enter_supported_source"), true)
      return
    }

    this.performImport({ source })
  }

  stateChanged() {
    const state = this.stateTarget.value
    const placeholder = this.sourceTarget.dataset[`placeholder${state[0].toUpperCase()}${state.slice(1)}`]
    if (placeholder) this.sourceTarget.placeholder = placeholder
  }

  async performImport({ file, source, cameraCapture = false }) {
    this.buttonTargets.forEach(button => { button.disabled = true })
    this.showStatus(this.message("reading_items"))

    try {
      const body = new FormData()
      if (source) body.append("source", source)
      else if (file) body.append("file", file)
      const response = await fetch(this.urlValue, {
        method: "POST",
        headers: { "X-CSRF-Token": document.querySelector("meta[name='csrf-token']")?.content || "", Accept: "application/json" },
        body
      })
      const result = await response.json()
      if (!response.ok && response.status !== 202) throw new Error(result.error || this.message("import_failed"))

      if (result.ocr_queued) {
        this.showStatus(this.message("ocr_queued"))
        if (this.hasDraftsUrlValue) {
          window.location.assign(this.draftsUrlValue)
        }
        return
      }

      this.showSourceSummary(result.draft)

      this.duplicateConfirmed = false
      if (result.duplicate_transaction) {
        if (!window.confirm(this.message("duplicate_transaction"))) return
        this.duplicateConfirmed = true
      }

      this.evidenceSignedIds = result.evidence_signed_ids || []

      if (this.hasTransactionUrlValue) {
        this.pendingDraft = result.draft
        this.importedFile = file
        this.cameraCapture = cameraCapture
        this.continueButtonTarget.hidden = false
        this.continueButtonTarget.disabled = false
        this.saveDraftButtonTarget.hidden = false
        this.saveDraftButtonTarget.disabled = false
        this.showStatus(this.reviewMessageValue.replace("%{count}", result.draft.items.length))
      } else {
        this.applyDraft(result.draft)
        this.evidenceSignedIds.forEach(signedId => this.attachImportedReceipt(signedId))
        this.showStatus(this.reviewMessageValue.replace("%{count}", result.draft.items.length))
      }
    } catch (error) {
      this.showStatus(this.localizedError(error, "import_failed"), true)
    } finally {
      this.buttonTargets.forEach(button => {
        button.disabled = button === this.importButtonTarget ? !this.fileTarget.files[0] : false
      })
    }
  }

  async continueToTransaction() {
    if (!this.pendingDraft || !this.hasTransactionUrlValue) return

    this.continueButtonTarget.disabled = true
    this.showStatus(this.message("preparing"))

    try {
      const sourceFile = this.shouldOmitCameraSource() ? null : this.sourceFileForPendingDraft()
      const receiptSignedId = sourceFile ? await this.uploadReceipt(sourceFile) : null
      sessionStorage.setItem(PENDING_DRAFT_KEY, JSON.stringify({
        transactionType: this.transactionTypeValue,
        draft: this.pendingDraft,
        duplicateConfirmed: this.duplicateConfirmed,
        receiptSignedId,
        evidenceSignedIds: this.evidenceSignedIds || []
      }))
      window.location.assign(this.transactionUrlValue)
    } catch (error) {
      this.continueButtonTarget.disabled = false
      this.showStatus(this.localizedError(error, "upload_failed"), true)
    }
  }

  async saveForLater() {
    if (!this.pendingDraft || !this.hasDraftsUrlValue) return

    this.saveDraftButtonTarget.disabled = true
    this.showStatus(this.message("saving_draft"))

    try {
      const sourceSignedId = this.importedFile && !this.shouldOmitCameraSource() ? await this.uploadReceipt(this.importedFile) : null
      let response = await fetch(this.draftsUrlValue, {
        method: "POST",
        headers: {
          "X-CSRF-Token": document.querySelector("meta[name='csrf-token']")?.content || "",
          Accept: "application/json",
          "Content-Type": "application/json"
        },
        body: JSON.stringify({ draft: this.pendingDraft, source_signed_id: sourceSignedId, evidence_signed_ids: this.evidenceSignedIds || [] })
      })
      let result = await response.json()
      if (response.status === 409 && result.existing_draft_url) {
        if (!window.confirm(result.error)) {
          window.location.assign(result.existing_draft_url)
          return
        }
        response = await fetch(this.draftsUrlValue, {
          method: "POST",
          headers: { "X-CSRF-Token": document.querySelector("meta[name='csrf-token']")?.content || "", Accept: "application/json", "Content-Type": "application/json" },
          body: JSON.stringify({ draft: this.pendingDraft, source_signed_id: sourceSignedId, evidence_signed_ids: this.evidenceSignedIds || [], duplicate_confirmed: true })
        })
        result = await response.json()
      }
      if (!response.ok) throw new Error(result.error || this.message("import_failed"))

      this.showStatus(this.message("draft_saved"))
      this.pendingDraft = null
      this.importedFile = null
      this.cameraCapture = false
      this.evidenceSignedIds = []
      this.fileTarget.value = ""
      this.fileChosen()
      this.sourceTarget.value = ""
      this.continueButtonTarget.hidden = true
      this.saveDraftButtonTarget.hidden = true
    } catch (error) {
      this.saveDraftButtonTarget.disabled = false
      this.showStatus(this.localizedError(error, "upload_failed"), true)
    }
  }

  sourceFileForPendingDraft() {
    if (this.importedFile) return this.importedFile

    const manifest = {
      format: "finance-fiscal-receipt-draft-v1",
      saved_at: new Date().toISOString(),
      draft: this.pendingDraft
    }
    return new File([JSON.stringify(manifest)], "fiscal-receipt-source.json", { type: "application/json" })
  }

  shouldOmitCameraSource() {
    return this.cameraCapture && (this.evidenceSignedIds || []).length > 0
  }

  uploadReceipt(file) {
    return new Promise((resolve, reject) => {
      new DirectUpload(file, this.directUploadUrlValue).create((error, blob) => {
        if (error) reject(new Error(error))
        else resolve(blob.signed_id)
      })
    })
  }

  applyPendingDraft() {
    if (!this.element.matches("#transaction_form")) return

    if (this.hasPendingDraftValue && this.hasPendingDraftIdValue) {
      try {
        this.applyDraft(this.pendingDraftValue)
        this.element.removeAttribute("data-fiscal-import-pending-draft-value")
        this.element.removeAttribute("data-fiscal-import-pending-draft-id-value")
      } catch (error) {
        console.error("Could not apply the saved fiscal receipt draft", error)
      }
      return
    }

    const serialized = sessionStorage.getItem(PENDING_DRAFT_KEY)
    if (!serialized || !this.hasTransactionTypeValue) return

    let payload
    try {
      payload = JSON.parse(serialized)
    } catch {
      sessionStorage.removeItem(PENDING_DRAFT_KEY)
      return
    }
    if (payload.transactionType !== this.transactionTypeValue) return

    sessionStorage.removeItem(PENDING_DRAFT_KEY)
    try {
      this.applyDraft(payload.draft)
      const identity = this.element.querySelector("#fiscal_identity_token")
      if (identity) identity.value = payload.draft.identity_token || ""
      const confirmation = this.element.querySelector("[name='fiscal_duplicate_confirmed']")
      if (confirmation && payload.duplicateConfirmed) confirmation.checked = true
      if (payload.receiptSignedId) this.attachImportedReceipt(payload.receiptSignedId)
      for (const signedId of payload.evidenceSignedIds || []) this.attachImportedReceipt(signedId)
    } catch (error) {
      console.error("Could not apply the imported fiscal receipt draft", error)
    }
  }

  attachImportedReceipt(signedId) {
    const container = this.element.querySelector("[data-attachment-upload-target='hiddenContainer']")
    if (!container) return

    const modelName = this.element.dataset.attachmentUploadModelNameValue
    const input = document.createElement("input")
    input.type = "hidden"
    input.name = `${modelName}[receipts][]`
    input.value = signedId
    container.appendChild(input)
  }

  applyDraft(draft) {
    const splitTab = this.element.querySelector("[data-value='split']")
    const composite = this.application.getControllerForElementAndIdentifier(this.element, "composite-transaction")
    const priceMask = this.application.getControllerForElementAndIdentifier(this.element, "price-mask")
    if (!splitTab || splitTab.disabled || !composite || !priceMask) throw new Error(this.message("split_unavailable"))

    this.fiscalDraftActive = true
    this.showSourceSummary(draft)
    const identity = this.element.querySelector("#fiscal_identity_token")
    if (identity && draft.identity_token) identity.value = draft.identity_token
    const confirmation = this.element.querySelector("[name='fiscal_duplicate_confirmed']")
    if (confirmation && this.duplicateConfirmed) confirmation.checked = true

    splitTab.click()
    composite.clearAllRows()
    priceMask.setSignForSelector(".sign-based", "-")

    const description = this.parentDescriptionInput()
    if (description) description.value = draft.issuer || "Cupom fiscal"
    const parentPrice = this.parentPriceInput()
    parentPrice.value = _applyMask((-Number(draft.total_cents || 0)).toString())
    parentPrice.dispatchEvent(new Event("input", { bubbles: true }))

    ;(draft.items || []).forEach((item) => {
      composite.addRow()
      const row = composite.activeRows.at(-1)
      if (item.confidence) row.dataset.ocrConfidence = item.confidence
      if (item.ocr_original) row.dataset.ocrOriginal = typeof item.ocr_original === "string" ? item.ocr_original : JSON.stringify(item.ocr_original)
      if (item.confidence === "low") {
        row.classList.add("border-l-4", "border-amber-500", "pl-2")
      } else if (item.confidence === "medium") {
        row.classList.add("border-l-2", "border-amber-300", "pl-1")
      }
      row.querySelector("input[name$='[description]']").value = item.description
      const price = row.querySelector("[data-composite-transaction-target~='itemPrice']")
      price.value = _applyMask((-item.price_cents).toString())
      price.dispatchEvent(new Event("input", { bubbles: true }))
    })
    if (draft.freight_cents > 0) {
      composite.addRow()
      const row = composite.activeRows.at(-1)
      row.querySelector("input[name$='[description]']").value = this.freightLabelValue
      const price = row.querySelector("[data-composite-transaction-target~='itemPrice']")
      price.value = _applyMask((-draft.freight_cents).toString())
      price.dispatchEvent(new Event("input", { bubbles: true }))
    }
    if (draft.discount_cents > 0) {
      composite.addDiscount()
      const discount = composite.activeRows.find(row => row.dataset.discount === "true")
      const price = discount.querySelector("[data-composite-transaction-target~='itemPrice']")
      price.value = _applyMask(draft.discount_cents.toString())
      price.dispatchEvent(new Event("input", { bubbles: true }))
    }
    composite.recalculate()
    this.applyIssueTimestamp(draft.issued_at)
  }

  showSourceSummary(draft) {
    const summary = this.element.querySelector("[data-fiscal-import-summary]")
    if (!summary) return

    const amounts = {
      products: (draft.items || []).reduce((sum, item) => sum + Number(item.price_cents || 0), 0),
      discount: Number(draft.discount_cents || 0),
      freight: Number(draft.freight_cents || 0),
      total: Number(draft.total_cents || 0),
      difference: Number(draft.difference_cents || 0)
    }
    const formatter = new Intl.NumberFormat("pt-BR", { style: "currency", currency: "BRL" })
    Object.entries(amounts).forEach(([key, amount]) => {
      const el = summary.querySelector(`[data-fiscal-summary-amount='${key}']`)
      if (el) el.textContent = formatter.format(amount / 100)
    })
    summary.hidden = false

    if (this.hasSourceBadgeTarget) {
      if (draft.source === "ocr") {
        this.sourceBadgeTarget.textContent = this.message("source_badge")
        this.sourceBadgeTarget.classList.remove("hidden")
      } else {
        this.sourceBadgeTarget.classList.add("hidden")
      }
    }

    this.renderFieldConfidences(draft, summary)
    this.renderSourceComparison(draft, formatter, summary)
    this.updateDifferenceGate(amounts.difference, formatter, summary)
  }

  renderFieldConfidences(draft, summary = this.element.querySelector("[data-fiscal-import-summary]")) {
    const container = summary?.querySelector("[data-fiscal-import-target='fieldConfidences']")
    if (!container) return

    const confidences = draft.fiscal_details?.field_confidences || draft.ocr_details?.field_confidences
    if (!confidences || typeof confidences !== "object") {
      container.classList.add("hidden")
      container.innerHTML = ""
      return
    }

    const fields = ["issuer", "total", "issued_at", "items"]
    const entries = fields.filter(field => confidences[field])
    if (entries.length === 0) {
      container.classList.add("hidden")
      container.innerHTML = ""
      return
    }

    const styles = {
      high: { icon: "✓", cls: "bg-emerald-50 text-emerald-700 border-emerald-200 dark:bg-emerald-950 dark:text-emerald-300 dark:border-emerald-800" },
      medium: { icon: "⚠", cls: "bg-amber-50 text-amber-700 border-amber-200 dark:bg-amber-950 dark:text-amber-300 dark:border-amber-800" },
      low: { icon: "✗", cls: "bg-rose-50 text-rose-700 border-rose-200 dark:bg-rose-950 dark:text-rose-300 dark:border-rose-800" }
    }

    container.innerHTML = ""
    entries.forEach((field) => {
      const level = String(confidences[field])
      const style = styles[level] || styles.low
      const badge = document.createElement("span")
      badge.className = `inline-flex items-center gap-1 rounded border px-1.5 py-0.5 text-[10px] font-medium ${style.cls}`
      badge.title = this.message(`confidence_${level}`)
      badge.textContent = `${style.icon} ${this.message(`field_${field}`)}`
      container.appendChild(badge)
    })
    container.classList.remove("hidden")
  }

  renderSourceComparison(draft, formatter, summary = this.element.querySelector("[data-fiscal-import-summary]")) {
    const container = summary?.querySelector("[data-fiscal-import-target='sourceComparisonContainer']")
    const list = summary?.querySelector("[data-fiscal-import-target='sourceComparisonList']")
    if (!container || !list) return

    const comparisons = Array.isArray(draft.fiscal_details?.source_comparison)
      ? draft.fiscal_details.source_comparison.filter(entry => entry.status === "conflict")
      : []

    if (comparisons.length === 0) {
      container.classList.add("hidden")
      list.innerHTML = ""
      return
    }

    list.innerHTML = ""
    comparisons.forEach((entry) => {
      const item = document.createElement("li")
      item.className = "flex flex-wrap items-center justify-between gap-2"
      const fieldLabel = this.message(`field_${entry.field}`)
      const structuredVal = this.formatComparisonValue(entry.field, entry.structured, formatter)
      const ocrVal = this.formatComparisonValue(entry.field, entry.ocr, formatter)
      item.textContent = `${fieldLabel}: ${this.message("comparison_structured")}: ${structuredVal} · ${this.message("comparison_ocr")}: ${ocrVal}`
      list.appendChild(item)
    })
    container.classList.remove("hidden")
  }

  formatComparisonValue(field, value, formatter) {
    if (field === "total_cents" && Number.isFinite(Number(value))) {
      return formatter.format(Number(value) / 100)
    }
    return String(value ?? "—")
  }

  handleCompositeRecalculated(event) {
    if (!this.fiscalDraftActive) return
    const diff = Number(event.detail?.diff || 0)
    const formatter = new Intl.NumberFormat("pt-BR", { style: "currency", currency: "BRL" })
    this.updateDifferenceGate(diff, formatter)
  }

  updateDifferenceGate(differenceCents, formatter, summary = this.element.querySelector("[data-fiscal-import-summary]")) {
    const container = summary?.querySelector("[data-fiscal-import-target='differenceGateContainer']") ||
      (this.hasDifferenceGateContainerTarget ? this.differenceGateContainerTarget : null)
    const ack = summary?.querySelector("[data-fiscal-import-target='differenceAck']") ||
      (this.hasDifferenceAckTarget ? this.differenceAckTarget : null)
    const label = summary?.querySelector("[data-fiscal-import-target='differenceGateLabel']") ||
      (this.hasDifferenceGateLabelTarget ? this.differenceGateLabelTarget : null)
    if (!container) return

    const diffAbs = Math.abs(Number(differenceCents || 0))
    if (diffAbs > 5) {
      container.classList.remove("hidden")
      if (label) {
        const diffFormatted = formatter.format(diffAbs / 100)
        label.textContent = this.message("difference_gate").replace("%{amount}", diffFormatted)
      }
      this.toggleSubmitButtons(Boolean(ack?.checked))
    } else {
      container.classList.add("hidden")
      if (ack) ack.checked = false
      this.toggleSubmitButtons(true)
    }
  }

  acknowledgeDifference() {
    if (!this.hasDifferenceAckTarget) return
    this.toggleSubmitButtons(this.differenceAckTarget.checked)
  }

  toggleSubmitButtons(enabled) {
    const submits = this.element.querySelectorAll("button[type='submit']:not([data-reactive-form-target='updateButton'])")
    submits.forEach(btn => {
      btn.disabled = !enabled
    })
  }

  applyIssueTimestamp(issuedAt) {
    const match = issuedAt?.match(/^(\d{4}-\d{2}-\d{2})T(\d{2}:\d{2})/)
    const input = this.element.querySelector(".transaction-date")
    if (!match || !input) return

    input.value = match[1] + "T" + match[2]
    input.closest("[data-controller~='datetime-input']")?.dispatchEvent(
      new CustomEvent("datetime-input:refresh", { bubbles: true })
    )

    this.application
      .getControllerForElementAndIdentifier(this.element, "reactive-form")
      ?.updateInstallmentsDates()
  }

  async readImageQr(file) {
    const bitmap = await createImageBitmap(file)
    try {
      if (bitmap.width * bitmap.height > 25_000_000) throw new Error(this.message("image_too_large"))

      return await decodeImageSource(bitmap, bitmap.width, bitmap.height)
    } finally {
      bitmap.close()
    }
  }

  parentDescriptionInput() {
    return this.element.querySelector("input[name$='[description]']:not([name*='[line_items_attributes]'])")
  }

  parentPriceInput() {
    return this.element.querySelector("#transaction_price")
  }

  showStatus(message, error = false) {
    this.statusTarget.textContent = message
    this.statusTarget.classList.toggle("text-rose-600", error)
    this.statusTarget.classList.toggle("text-emerald-700", !error)
  }

  message(key) {
    return this.messagesValue?.[key] || key
  }

  localizedError(error, fallbackKey) {
    const message = error?.message
    const localizedMessages = Object.values(this.messagesValue || {})
    return localizedMessages.includes(message) ? message : this.message(fallbackKey)
  }
}
