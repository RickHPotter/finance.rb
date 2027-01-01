import { Check } from "lucide-react";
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
  const isPt = locale === "pt-BR";
  const t = getTranslations(locale);
  const [paletteOpen, setPaletteOpen] = useState(false);

  const normalizedBg = parseHexRgb(colour) ? colour : "#0f172a";
  const autoFg = resolveAutoTextColour(normalizedBg);
  const effectiveFg =
    textColourMode === "automatic"
      ? autoFg
      : parseHexRgb(manualTextColour)
        ? manualTextColour
        : "#ffffff";
  const ratio = computeContrastRatio(normalizedBg, effectiveFg);
  const passesAa = ratio !== null && ratio >= 4.5;
  const previewLabel = previewName.trim() || (isPt ? "Categoria" : "Preview");

  const interactionStates = [
    {
      key: "normal",
      label: isPt ? "Normal" : "Normal",
      extraClass: "",
      selected: false,
      disabled: false,
    },
    {
      key: "hover",
      label: "Hover",
      extraClass: "brightness-110 shadow-md scale-[1.02]",
      selected: false,
      disabled: false,
    },
    {
      key: "focus",
      label: isPt ? "Foco" : "Focus",
      extraClass: "ring-2 ring-sky-500 ring-offset-2 ring-offset-background",
      selected: false,
      disabled: false,
    },
    {
      key: "selected",
      label: isPt ? "Selecionado" : "Selected",
      extraClass: "ring-2 ring-sky-600/80 dark:ring-sky-400/80",
      selected: true,
      disabled: false,
    },
    {
      key: "disabled",
      label: isPt ? "Desativado" : "Disabled",
      extraClass: "opacity-45 cursor-not-allowed",
      selected: false,
      disabled: true,
    },
  ] as const;

  return (
    <section
      aria-labelledby="category-colour-accessibility-heading"
      className="space-y-4 rounded-xl border border-border/80 bg-muted/20 p-4 dark:border-slate-800 dark:bg-slate-950/40"
    >
      <div>
        <h2
          id="category-colour-accessibility-heading"
          className="text-xs font-bold uppercase tracking-[0.16em] text-foreground"
        >
          {isPt ? "Cores Acessíveis da Categoria" : "Accessible Category Colours"}
        </h2>
        <p className="mt-1 text-xs text-muted-foreground">
          {isPt
            ? "Escolha a cor de fundo e confira o contraste WCAG AA nos temas claro, escuro e estados de interação."
            : "Choose a background colour and verify WCAG AA contrast across light, dark, and interaction states."}
        </p>
      </div>

      <div className="grid gap-4 lg:grid-cols-2">
        <div className="space-y-3 rounded-lg border border-border/80 bg-card p-3.5 dark:border-slate-800">
          <div className="flex items-center gap-3.5">
            <button
              type="button"
              aria-label={t.colourPaletteToggle}
              aria-expanded={paletteOpen}
              onClick={() => setPaletteOpen((o) => !o)}
              className="inline-flex size-11 shrink-0 cursor-pointer items-center justify-center rounded-full border border-slate-300 bg-white shadow-xs transition-transform hover:scale-105 dark:border-slate-700 dark:bg-slate-900"
            >
              <span
                className="size-8 rounded-full border border-black/10"
                style={{ backgroundColor: normalizedBg }}
              />
            </button>
            <div className="min-w-0 flex-1 space-y-1.5">
              <Label htmlFor={id}>{t.hexColourLabel}</Label>
              <div className="flex items-center gap-2">
                <input
                  type="color"
                  aria-label={t.customColourInputLabel}
                  value={normalizedBg}
                  onChange={(e) => onChangeColour(e.target.value)}
                  className="h-10 w-12 shrink-0 cursor-pointer rounded-lg border border-border bg-transparent p-0.5"
                />
                <Input
                  id={id}
                  value={colour}
                  onChange={(e) => onChangeColour(e.target.value)}
                  className="font-mono uppercase"
                />
              </div>
            </div>
          </div>
          <p className="text-xs text-muted-foreground">
            {isPt
              ? "Clique no círculo colorido para abrir a paleta curada de 40 cores."
              : "Click the colour swatch to open the curated 40-colour palette."}
          </p>

          {paletteOpen && (
            <div
              role="region"
              aria-label={t.colourPaletteToggle}
              className="grid grid-cols-8 gap-2 rounded-lg border border-border bg-background p-3 sm:grid-cols-10"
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
                  className="h-7 w-7 cursor-pointer rounded border border-border shadow-xs transition-transform hover:scale-110"
                  style={{ backgroundColor: swatch.hex }}
                />
              ))}
            </div>
          )}
        </div>

        <div className="space-y-3">
          <fieldset className="rounded-lg border border-border/80 bg-card p-3.5 dark:border-slate-800">
            <legend className="px-1 text-xs font-semibold uppercase tracking-wide text-muted-foreground">
              {isPt ? "Modo da cor do texto" : "Text colour mode"}
            </legend>
            <div className="mt-2 grid grid-cols-2 gap-2.5">
              <button
                type="button"
                aria-pressed={textColourMode === "automatic"}
                onClick={() => onChangeTextColourMode("automatic")}
                className={`cursor-pointer rounded-lg border p-2.5 text-left transition-colors ${
                  textColourMode === "automatic"
                    ? "border-sky-500 bg-sky-500/10 text-foreground dark:border-sky-400 dark:bg-sky-500/15"
                    : "border-border bg-background/70 text-muted-foreground hover:bg-accent/50"
                }`}
              >
                <span className="block text-sm font-semibold text-foreground">
                  {t.autoContrastLabel}
                </span>
                <span className="mt-0.5 block text-xs text-muted-foreground">
                  {isPt ? "Calcula branco ou preto ideal" : "Picks best white or black"}
                </span>
              </button>
              <button
                type="button"
                aria-pressed={textColourMode === "manual"}
                onClick={() => onChangeTextColourMode("manual")}
                className={`cursor-pointer rounded-lg border p-2.5 text-left transition-colors ${
                  textColourMode === "manual"
                    ? "border-sky-500 bg-sky-500/10 text-foreground dark:border-sky-400 dark:bg-sky-500/15"
                    : "border-border bg-background/70 text-muted-foreground hover:bg-accent/50"
                }`}
              >
                <span className="block text-sm font-semibold text-foreground">
                  {t.manualContrastLabel}
                </span>
                <span className="mt-0.5 block text-xs text-muted-foreground">
                  {isPt ? "Define uma cor personalizada" : "Choose a custom text hex"}
                </span>
              </button>
            </div>
          </fieldset>

          {textColourMode === "manual" && (
            <div className="flex items-center gap-3 rounded-lg border border-border/80 bg-card p-3.5 dark:border-slate-800">
              <input
                type="color"
                aria-label={isPt ? "Cor manual do texto" : "Manual text colour"}
                value={parseHexRgb(manualTextColour) ? manualTextColour : "#ffffff"}
                onChange={(e) => onChangeManualTextColour(e.target.value)}
                className="h-10 w-12 shrink-0 cursor-pointer rounded-lg border border-border bg-transparent p-0.5"
              />
              <div className="min-w-0 flex-1 space-y-1">
                <Label htmlFor={`${id}-manual-fg`}>
                  {isPt ? "Cor do texto (hex)" : "Foreground hex"}
                </Label>
                <Input
                  id={`${id}-manual-fg`}
                  aria-label={t.manualContrastLabel}
                  value={manualTextColour}
                  onChange={(e) => onChangeManualTextColour(e.target.value)}
                  className="font-mono uppercase"
                />
              </div>
            </div>
          )}
        </div>
      </div>

      <div
        role="status"
        aria-live="polite"
        className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-border/80 bg-card px-3.5 py-2.5 text-sm dark:border-slate-800"
      >
        <div className="flex flex-wrap items-center gap-2.5">
          <span className="font-mono font-semibold text-foreground">
            {isPt ? "Contraste" : "Contrast"} {ratio !== null ? `${ratio.toFixed(1)}:1` : "—"}
          </span>
          <Badge variant={passesAa ? "secondary" : "destructive"}>
            {passesAa ? t.wcagPassLabel : t.wcagFailLabel}
          </Badge>
        </div>
        {!passesAa && textColourMode === "manual" && (
          <button
            type="button"
            onClick={() => onChangeManualTextColour(autoFg)}
            className="cursor-pointer text-xs font-semibold text-sky-600 hover:underline dark:text-sky-400"
          >
            {isPt ? `Aplicar sugestão (${autoFg})` : `Apply suggested (${autoFg})`}
          </button>
        )}
      </div>

      <div className="grid gap-3 sm:grid-cols-2">
        <div className="rounded-lg border border-slate-300 bg-white p-4 text-slate-900">
          <p className="mb-2.5 text-[11px] font-bold uppercase tracking-[0.14em] text-slate-600">
            {isPt ? "Prévia no tema claro" : "Light theme preview"}
          </p>
          <span
            className="inline-flex items-center rounded-md px-3 py-1 text-xs font-semibold shadow-xs"
            style={{ backgroundColor: normalizedBg, color: effectiveFg }}
          >
            {previewLabel}
          </span>
        </div>
        <div className="rounded-lg border border-slate-700 bg-slate-950 p-4 text-slate-100">
          <p className="mb-2.5 text-[11px] font-bold uppercase tracking-[0.14em] text-slate-400">
            {isPt ? "Prévia no tema escuro" : "Dark theme preview"}
          </p>
          <span
            className="inline-flex items-center rounded-md px-3 py-1 text-xs font-semibold shadow-xs"
            style={{ backgroundColor: normalizedBg, color: effectiveFg }}
          >
            {previewLabel}
          </span>
        </div>
      </div>

      <div className="rounded-lg border border-border/80 bg-card p-3.5 dark:border-slate-800">
        <p className="mb-3 text-[11px] font-bold uppercase tracking-[0.14em] text-muted-foreground">
          {isPt ? "Estados de interação" : "Interaction states"}
        </p>
        <div className="flex flex-wrap gap-4">
          {interactionStates.map((st) => (
            <div key={st.key} className="space-y-1 text-center">
              <small className="block text-[11px] text-muted-foreground">{st.label}</small>
              <span
                aria-disabled={st.disabled || undefined}
                className={`inline-flex items-center gap-1 rounded-md px-3 py-1 text-xs font-semibold shadow-xs transition-all ${st.extraClass}`}
                style={{ backgroundColor: normalizedBg, color: effectiveFg }}
              >
                {st.selected && <Check className="h-3 w-3 shrink-0" />}
                <span>{previewLabel}</span>
              </span>
            </div>
          ))}
        </div>
      </div>
    </section>
  );
}
