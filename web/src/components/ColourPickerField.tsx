import { useState } from "react";
import { Badge } from "@/components/ui/badge";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { useAuth } from "@/lib/auth-context";
import { getTranslations } from "@/lib/i18n";
import type { TextColourMode } from "@/types/generated/TextColourMode";

export const RAILS_CURATED_COLOURS: ReadonlyArray<{ name: string; hex: string }> = [
  { name: "Slate 100", hex: "#f1f5f9" },
  { name: "Gray", hex: "#9ca3af" },
  { name: "Slate", hex: "#64748b" },
  { name: "Greek", hex: "#5b6794" },
  { name: "Zinc", hex: "#71717a" },
  { name: "Stone", hex: "#78716c" },
  { name: "Urgency", hex: "#595657" },
  { name: "Silver", hex: "#4b5563" },
  { name: "Fun", hex: "#f8f67d" },
  { name: "Yellow", hex: "#facc15" },
  { name: "Gold", hex: "#eab308" },
  { name: "Dirt", hex: "#ca8a04" },
  { name: "Sand", hex: "#dfd6ac" },
  { name: "Cyan", hex: "#06b6d4" },
  { name: "Sky", hex: "#0ea5e9" },
  { name: "Blue", hex: "#3b82f6" },
  { name: "Indigo", hex: "#6366f1" },
  { name: "Navy", hex: "#001861" },
  { name: "Oldmoney", hex: "#b9c58f" },
  { name: "Lettuce", hex: "#93c560" },
  { name: "Money", hex: "#34a853" },
  { name: "Lime", hex: "#84cc16" },
  { name: "Green", hex: "#22c55e" },
  { name: "Emerald", hex: "#10b981" },
  { name: "Teal", hex: "#14b8a6" },
  { name: "Book", hex: "#2f7361" },
  { name: "Forest", hex: "#1c6546" },
  { name: "Rose", hex: "#f43f5e" },
  { name: "Red", hex: "#ef4444" },
  { name: "Gift", hex: "#ce2d46" },
  { name: "Honda", hex: "#cc0000" },
  { name: "Meat", hex: "#f9906f" },
  { name: "Bronze", hex: "#c9a95f" },
  { name: "Amber", hex: "#f59e0b" },
  { name: "Orange", hex: "#f97316" },
  { name: "Pink", hex: "#ec4899" },
  { name: "Fuchsia", hex: "#d946ef" },
  { name: "Purple", hex: "#a855f7" },
  { name: "Violet", hex: "#8b5cf6" },
  { name: "Plum", hex: "#6a2d5c" },
];

function parseHexRgb(raw: string): [number, number, number] | null {
  const m = /^#?([0-9a-f]{6})$/i.exec(raw.trim());
  if (!m) return null;
  const n = Number.parseInt(m[1], 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

function relativeLuminance(rgb: [number, number, number]): number {
  const linear = rgb.map((ch) => {
    const srgb = ch / 255;
    return srgb <= 0.03928 ? srgb / 12.92 : ((srgb + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * linear[0] + 0.7152 * linear[1] + 0.0722 * linear[2];
}

export function computeContrastRatio(bgHex: string, fgHex: string): number | null {
  const bg = parseHexRgb(bgHex);
  const fg = parseHexRgb(fgHex);
  if (!bg || !fg) return null;
  const l1 = relativeLuminance(bg);
  const l2 = relativeLuminance(fg);
  const hi = Math.max(l1, l2);
  const lo = Math.min(l1, l2);
  return (hi + 0.05) / (lo + 0.05);
}

export function resolveAutoTextColour(bgHex: string): string {
  const whiteRatio = computeContrastRatio(bgHex, "#ffffff") ?? 0;
  const blackRatio = computeContrastRatio(bgHex, "#000000") ?? 0;
  return whiteRatio >= blackRatio ? "#ffffff" : "#000000";
}

export function ColourPickerField({
  id = "cat-colour",
  previewName,
  colour,
  onChangeColour,
  textColourMode,
  onChangeTextColourMode,
  manualTextColour,
  onChangeManualTextColour,
}: {
  id?: string;
  previewName: string;
  colour: string;
  onChangeColour: (next: string) => void;
  textColourMode: TextColourMode;
  onChangeTextColourMode: (next: TextColourMode) => void;
  manualTextColour: string;
  onChangeManualTextColour: (next: string) => void;
}) {
  const { locale } = useAuth();
  const t = getTranslations(locale);
  const [paletteOpen, setPaletteOpen] = useState(false);

  const normalizedBg = parseHexRgb(colour) ? colour : "#0f172a";
  const effectiveFg =
    textColourMode === "automatic"
      ? resolveAutoTextColour(normalizedBg)
      : parseHexRgb(manualTextColour)
        ? manualTextColour
        : "#ffffff";
  const ratio = computeContrastRatio(normalizedBg, effectiveFg);
  const passesAa = ratio !== null && ratio >= 4.5;

  return (
    <div className="space-y-3 rounded-xl border border-border bg-muted/20 p-3">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-center gap-3">
          <button
            type="button"
            aria-label={t.colourPaletteToggle}
            aria-expanded={paletteOpen}
            onClick={() => setPaletteOpen((o) => !o)}
            className="inline-flex size-10 items-center justify-center rounded-full border border-slate-400 bg-white shadow-xs"
          >
            <span
              className="size-7 rounded-full border border-slate-300"
              style={{ backgroundColor: normalizedBg }}
            />
          </button>

          <div className="space-y-1">
            <Label htmlFor={id}>{t.hexColourLabel}</Label>
            <div className="flex items-center gap-2">
              <input
                type="color"
                aria-label={t.customColourInputLabel}
                value={normalizedBg}
                onChange={(e) => onChangeColour(e.target.value)}
                className="h-8 w-10 cursor-pointer rounded border border-border bg-transparent"
              />
              <Input
                id={id}
                value={colour}
                onChange={(e) => onChangeColour(e.target.value)}
                className="w-32 font-mono uppercase"
              />
            </div>
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <div className="flex items-center gap-1 rounded-md border border-border bg-background p-1 text-xs">
            <button
              type="button"
              aria-pressed={textColourMode === "automatic"}
              onClick={() => onChangeTextColourMode("automatic")}
              className={`rounded px-2 py-1 font-medium ${
                textColourMode === "automatic"
                  ? "bg-primary text-primary-foreground"
                  : "text-muted-foreground"
              }`}
            >
              {t.autoContrastLabel}
            </button>
            <button
              type="button"
              aria-pressed={textColourMode === "manual"}
              onClick={() => onChangeTextColourMode("manual")}
              className={`rounded px-2 py-1 font-medium ${
                textColourMode === "manual"
                  ? "bg-primary text-primary-foreground"
                  : "text-muted-foreground"
              }`}
            >
              {t.manualContrastLabel}
            </button>
          </div>

          {textColourMode === "manual" && (
            <Input
              aria-label={t.manualContrastLabel}
              value={manualTextColour}
              onChange={(e) => onChangeManualTextColour(e.target.value)}
              className="w-28 font-mono uppercase"
            />
          )}

          <Badge variant={passesAa ? "secondary" : "destructive"}>
            {ratio !== null ? `${ratio.toFixed(1)}:1` : "—"} ·{" "}
            {passesAa ? t.wcagPassLabel : t.wcagFailLabel}
          </Badge>

          <span
            className="rounded-md px-3 py-1 text-xs font-semibold shadow-xs"
            style={{ backgroundColor: normalizedBg, color: effectiveFg }}
          >
            {previewName.trim() || "Preview"}
          </span>
        </div>
      </div>

      {paletteOpen && (
        <div
          role="region"
          aria-label={t.colourPaletteToggle}
          className="grid grid-cols-8 gap-2 rounded-lg border border-border bg-card p-3 sm:grid-cols-10"
        >
          {RAILS_CURATED_COLOURS.map((swatch) => (
            <button
              key={swatch.hex}
              type="button"
              title={swatch.name}
              aria-label={swatch.name}
              onClick={() => {
                onChangeColour(swatch.hex);
                setPaletteOpen(false);
              }}
              className="h-7 w-7 rounded border border-border shadow-xs transition-transform hover:scale-110"
              style={{ backgroundColor: swatch.hex }}
            />
          ))}
        </div>
      )}
    </div>
  );
}
