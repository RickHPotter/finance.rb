import { Calendar, ChevronLeft, ChevronRight, Clock, Minus, Plus } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { ModalDialog } from "@/components/ModalDialog";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { useAuth } from "@/lib/auth-context";
import { getTranslations } from "@/lib/i18n";
import { todayIsoDate } from "@/lib/money";

const VALID_24H_TIME_RE = /^([01]\d|2[0-3]):([0-5]\d)$/;
const VALID_12H_TIME_RE = /^(0?[1-9]|1[0-2]):([0-5]\d)$/;
const HOURS = Array.from({ length: 24 }, (_, i) => i);
const MINUTE_PRESETS = [0, 5, 10, 15, 20, 25, 30, 35, 40, 45, 50, 55];

function to12hDisplay(time24: string): { text: string; meridiem: "AM" | "PM" } {
  const { hour, minute } = parseTimeHHMM(time24);
  const meridiem: "AM" | "PM" = hour >= 12 ? "PM" : "AM";
  const h12 = hour % 12 === 0 ? 12 : hour % 12;
  return {
    text: `${String(h12).padStart(2, "0")}:${String(minute).padStart(2, "0")}`,
    meridiem,
  };
}

function from12hTo24h(text12: string, meridiem: "AM" | "PM"): string | null {
  const m = VALID_12H_TIME_RE.exec(text12.trim());
  if (!m) return null;
  let hour = Number(m[1]) % 12;
  if (meridiem === "PM") hour += 12;
  return formatTimeHHMM(hour, Number(m[2]));
}

function currentLocalTimeHHMM(): string {
  const now = new Date();
  return `${String(now.getHours()).padStart(2, "0")}:${String(now.getMinutes()).padStart(2, "0")}`;
}

function normalizeTimeDraft(raw: string): string {
  const cleaned = raw.replace(/[^0-9:]/g, "");
  if (!cleaned.includes(":") && cleaned.length >= 3 && cleaned.length <= 4) {
    const padded = cleaned.slice(0, 4);
    return `${padded.slice(0, 2)}:${padded.slice(2)}`;
  }
  return cleaned.slice(0, 5);
}

function parseIsoParts(iso: string): { year: number; month: number; day: number } {
  const match = /^(\d{4})-(\d{2})-(\d{2})/.exec(iso.trim());
  if (match) {
    return {
      year: Number(match[1]),
      month: Number(match[2]),
      day: Number(match[3]),
    };
  }
  const now = new Date();
  return {
    year: now.getFullYear(),
    month: now.getMonth() + 1,
    day: now.getDate(),
  };
}

function formatIso(year: number, month: number, day: number): string {
  return `${String(year).padStart(4, "0")}-${String(month).padStart(2, "0")}-${String(day).padStart(2, "0")}`;
}

function parseTimeHHMM(raw: string): { hour: number; minute: number } {
  const m = VALID_24H_TIME_RE.exec(raw.trim());
  if (!m) {
    const now = new Date();
    return { hour: now.getHours(), minute: now.getMinutes() };
  }
  return { hour: Number(m[1]), minute: Number(m[2]) };
}

function formatTimeHHMM(hour: number, minute: number): string {
  const h = ((hour % 24) + 24) % 24;
  const min = ((minute % 60) + 60) % 60;
  return `${String(h).padStart(2, "0")}:${String(min).padStart(2, "0")}`;
}

export function Time24hInput({
  id,
  ariaLabel,
  value,
  onChange,
  disabled = false,
  className,
}: {
  id?: string;
  ariaLabel: string;
  value: string;
  onChange: (nextHHMM: string) => void;
  disabled?: boolean;
  className?: string;
}) {
  const normalizedValue = value.slice(0, 5);
  const [draft, setDraft] = useState(normalizedValue);

  useEffect(() => {
    setDraft(normalizedValue);
  }, [normalizedValue]);

  return (
    <input
      id={id}
      type="text"
      inputMode="numeric"
      maxLength={5}
      placeholder="HH:MM"
      aria-label={ariaLabel}
      disabled={disabled}
      value={draft}
      onFocus={(e) => e.currentTarget.select()}
      onChange={(e) => {
        const next = normalizeTimeDraft(e.target.value);
        setDraft(next);
        if (VALID_24H_TIME_RE.test(next)) {
          onChange(next);
        }
      }}
      onBlur={() => {
        if (!VALID_24H_TIME_RE.test(draft)) {
          setDraft(normalizedValue);
        }
      }}
      className={className}
    />
  );
}

export function DatetimePickerInput({
  id,
  label,
  value,
  onChange,
  required = false,
  showTime = false,
  hideLabel = false,
}: {
  id: string;
  label: string;
  value: string;
  onChange: (next: string) => void;
  required?: boolean;
  showTime?: boolean;
  hideLabel?: boolean;
}) {
  const { locale, me } = useAuth();
  const isPt = locale === "pt-BR";
  const is12h = me?.preference?.time_format === "12h";
  const intlLocale = isPt ? "pt-BR" : "en-US";
  const t = getTranslations(locale);

  const [defaultTime] = useState(() => currentLocalTimeHHMM());
  const datePart = value.split("T")[0] ?? "";
  const explicitTime = value.split("T")[1]?.slice(0, 5) ?? "";
  const hasExplicitTime = Boolean(explicitTime);
  const timePart = explicitTime || defaultTime;
  const current12h = to12hDisplay(timePart);
  const [timeDraft, setTimeDraft] = useState(is12h ? current12h.text : timePart);

  const [pickerMode, setPickerMode] = useState<"calendar" | "clock" | null>(null);
  const [viewYear, setViewYear] = useState(() => parseIsoParts(datePart || todayIsoDate()).year);
  const [viewMonth, setViewMonth] = useState(() => parseIsoParts(datePart || todayIsoDate()).month);
  const [draftDate, setDraftDate] = useState(() => datePart || todayIsoDate());
  const [draftHour, setDraftHour] = useState(() => parseTimeHHMM(timePart).hour);
  const [draftMinute, setDraftMinute] = useState(() => parseTimeHHMM(timePart).minute);

  useEffect(() => {
    setTimeDraft(is12h ? to12hDisplay(timePart).text : timePart);
  }, [timePart, is12h]);

  useEffect(() => {
    if (showTime && datePart && !hasExplicitTime) {
      onChange(`${datePart}T${timePart}`);
    }
  }, [showTime, datePart, hasExplicitTime, timePart, onChange]);

  const openPicker = (mode: "calendar" | "clock") => {
    const parts = parseIsoParts(datePart || todayIsoDate());
    const tm = parseTimeHHMM(timePart);
    setViewYear(parts.year);
    setViewMonth(parts.month);
    setDraftDate(datePart || todayIsoDate());
    setDraftHour(tm.hour);
    setDraftMinute(tm.minute);
    setPickerMode(mode);
  };

  const shiftMonth = (delta: number) => {
    const d = new Date(viewYear, viewMonth - 1 + delta, 1);
    setViewYear(d.getFullYear());
    setViewMonth(d.getMonth() + 1);
  };

  const calendarDays = useMemo(() => {
    const firstWeekday = new Date(viewYear, viewMonth - 1, 1).getDay();
    const daysInMonth = new Date(viewYear, viewMonth, 0).getDate();
    const cells: Array<number | null> = [];
    for (let i = 0; i < firstWeekday; i++) cells.push(null);
    for (let d = 1; d <= daysInMonth; d++) cells.push(d);
    return cells;
  }, [viewYear, viewMonth]);

  const weekdayLabels = useMemo(() => {
    const fmt = new Intl.DateTimeFormat(intlLocale, { weekday: "short" });
    return Array.from({ length: 7 }, (_, i) => {
      const labelStr = fmt.format(new Date(2026, 1, 1 + i)).replace(/\.$/, "");
      return labelStr.slice(0, 3);
    });
  }, [intlLocale]);

  const monthTitle = useMemo(() => {
    const raw = new Intl.DateTimeFormat(intlLocale, { month: "long", year: "numeric" }).format(
      new Date(viewYear, viewMonth - 1, 1),
    );
    return raw.charAt(0).toUpperCase() + raw.slice(1);
  }, [intlLocale, viewYear, viewMonth]);

  const todayStr = todayIsoDate();

  const applySelection = (nextDate: string, nextHour: number, nextMinute: number) => {
    const nextTime = formatTimeHHMM(nextHour, nextMinute);
    onChange(showTime ? `${nextDate}T${nextTime}` : nextDate);
    setPickerMode(null);
  };

  return (
    <div className="space-y-1">
      {!hideLabel && (
        <div className="flex items-center justify-between gap-2">
          <Label htmlFor={id}>{label}</Label>
          <button
            type="button"
            tabIndex={-1}
            onClick={() =>
              onChange(showTime ? `${todayIsoDate()}T${currentLocalTimeHHMM()}` : todayIsoDate())
            }
            className="text-xs font-medium text-sky-600 hover:underline dark:text-sky-400"
          >
            {t.todayLabel}
          </button>
        </div>
      )}
      <div className={showTime ? "flex items-center gap-1.5" : "relative flex items-center"}>
        <div className="relative flex min-w-0 flex-1 items-center">
          <button
            type="button"
            tabIndex={-1}
            onClick={() => openPicker("calendar")}
            aria-label={isPt ? "Abrir calendário" : "Open calendar"}
            title={isPt ? "Abrir calendário" : "Open calendar"}
            className="absolute left-1 z-10 inline-flex h-7 w-7 cursor-pointer items-center justify-center rounded-sm text-muted-foreground transition-colors hover:bg-accent hover:text-foreground"
          >
            <Calendar className="h-3.5 w-3.5" aria-hidden="true" />
          </button>
          <Input
            id={id}
            aria-label={hideLabel ? label : undefined}
            type="date"
            value={datePart}
            onKeyDown={(e) => {
              if (e.key === " ") {
                e.preventDefault();
                openPicker("calendar");
              }
            }}
            onChange={(e) => {
              const nextDate = e.target.value;
              onChange(showTime ? `${nextDate}T${timePart}` : nextDate);
            }}
            required={required}
            className="min-w-0 pl-8 pr-2 [&::-webkit-calendar-picker-indicator]:hidden [&::-webkit-inner-spin-button]:hidden"
          />
        </div>
        {showTime && (
          <div className="flex shrink-0 items-center gap-1">
            <div className="relative flex w-[5.5rem] shrink-0 items-center">
              <button
                type="button"
                tabIndex={-1}
                onClick={() => openPicker("clock")}
                aria-label={isPt ? "Abrir relógio" : "Open time picker"}
                title={isPt ? "Abrir relógio" : "Open time picker"}
                className="absolute left-1 z-10 inline-flex h-7 w-6 cursor-pointer items-center justify-center rounded-sm text-muted-foreground transition-colors hover:bg-accent hover:text-foreground"
              >
                <Clock className="h-3.5 w-3.5" aria-hidden="true" />
              </button>
              <Input
                id={`${id}-time`}
                type="text"
                inputMode="numeric"
                maxLength={5}
                placeholder={is12h ? "hh:mm" : "HH:MM"}
                aria-label={isPt ? "Hora" : "Time"}
                value={timeDraft}
                onFocus={(e) => e.currentTarget.select()}
                onChange={(e) => {
                  const next = normalizeTimeDraft(e.target.value);
                  setTimeDraft(next);
                  if (is12h) {
                    const converted = from12hTo24h(next, current12h.meridiem);
                    if (converted) {
                      onChange(`${datePart || todayIsoDate()}T${converted}`);
                    }
                  } else if (VALID_24H_TIME_RE.test(next)) {
                    onChange(`${datePart || todayIsoDate()}T${next}`);
                  }
                }}
                onBlur={() => {
                  if (is12h) {
                    if (!from12hTo24h(timeDraft, current12h.meridiem)) {
                      setTimeDraft(current12h.text);
                    }
                  } else if (!VALID_24H_TIME_RE.test(timeDraft)) {
                    setTimeDraft(timePart);
                  }
                }}
                required={required}
                className="pl-7 pr-1.5 font-mono"
              />
            </div>
            {is12h && (
              <button
                type="button"
                aria-label={isPt ? "Alternar AM/PM" : "Toggle AM/PM"}
                onClick={() => {
                  const nextMeridiem = current12h.meridiem === "AM" ? "PM" : "AM";
                  const converted = from12hTo24h(current12h.text, nextMeridiem);
                  if (converted) {
                    onChange(`${datePart || todayIsoDate()}T${converted}`);
                  }
                }}
                className="h-10 rounded-md border border-border bg-background px-2 font-mono text-xs font-semibold hover:bg-accent"
              >
                {current12h.meridiem}
              </button>
            )}
          </div>
        )}
      </div>

      <ModalDialog
        open={pickerMode !== null}
        title={label}
        onClose={() => setPickerMode(null)}
      >
        <div className="space-y-4">
          {showTime && (
            <div className="grid grid-cols-2 gap-1 rounded-md border border-border bg-muted/40 p-1">
              <button
                type="button"
                onClick={() => setPickerMode("calendar")}
                className={`inline-flex h-9 items-center justify-center gap-1.5 rounded-sm text-xs font-semibold transition-colors ${
                  pickerMode === "calendar"
                    ? "bg-background text-foreground shadow-xs"
                    : "text-muted-foreground hover:text-foreground"
                }`}
              >
                <Calendar className="h-3.5 w-3.5" aria-hidden="true" />
                <span>{draftDate}</span>
              </button>
              <button
                type="button"
                onClick={() => setPickerMode("clock")}
                className={`inline-flex h-9 items-center justify-center gap-1.5 rounded-sm font-mono text-xs font-semibold transition-colors ${
                  pickerMode === "clock"
                    ? "bg-background text-foreground shadow-xs"
                    : "text-muted-foreground hover:text-foreground"
                }`}
              >
                <Clock className="h-3.5 w-3.5" aria-hidden="true" />
                <span>{formatTimeHHMM(draftHour, draftMinute)}</span>
              </button>
            </div>
          )}

          {pickerMode === "calendar" && (
            <div className="space-y-3">
              <div className="flex items-center justify-between gap-2">
                <Button
                  type="button"
                  variant="outline"
                  size="sm"
                  className="h-9 w-9 p-0"
                  aria-label={isPt ? "Mês anterior" : "Previous month"}
                  onClick={() => shiftMonth(-1)}
                >
                  <ChevronLeft className="h-4 w-4" />
                </Button>
                <span className="text-sm font-semibold">{monthTitle}</span>
                <Button
                  type="button"
                  variant="outline"
                  size="sm"
                  className="h-9 w-9 p-0"
                  aria-label={isPt ? "Próximo mês" : "Next month"}
                  onClick={() => shiftMonth(1)}
                >
                  <ChevronRight className="h-4 w-4" />
                </Button>
              </div>

              <div className="grid grid-cols-7 gap-1 text-center text-[11px] font-semibold uppercase text-muted-foreground">
                {weekdayLabels.map((w, idx) => (
                  <span key={`${w}-${idx}`} className="py-1">
                    {w}
                  </span>
                ))}
              </div>

              <div className="grid grid-cols-7 gap-1">
                {calendarDays.map((day, idx) => {
                  if (day === null) {
                    return <span key={`empty-${idx}`} />;
                  }
                  const iso = formatIso(viewYear, viewMonth, day);
                  const isSelected = iso === draftDate;
                  const isToday = iso === todayStr;
                  return (
                    <button
                      key={iso}
                      type="button"
                      aria-label={iso}
                      onClick={() => {
                        setDraftDate(iso);
                        if (showTime) {
                          setPickerMode("clock");
                        } else {
                          applySelection(iso, draftHour, draftMinute);
                        }
                      }}
                      className={`inline-flex h-10 w-full cursor-pointer items-center justify-center rounded-md font-mono text-sm font-medium transition-colors ${
                        isSelected
                          ? "bg-primary font-bold text-primary-foreground shadow-xs"
                          : isToday
                            ? "border border-sky-500/60 bg-sky-500/10 text-sky-700 hover:bg-sky-500/20 dark:text-sky-300"
                            : "hover:bg-accent hover:text-accent-foreground"
                      }`}
                    >
                      {day}
                    </button>
                  );
                })}
              </div>

              <div className="flex items-center justify-between gap-2 border-t border-border pt-3">
                <Button
                  type="button"
                  variant="outline"
                  size="sm"
                  onClick={() => {
                    const today = parseIsoParts(todayStr);
                    setViewYear(today.year);
                    setViewMonth(today.month);
                    setDraftDate(todayStr);
                    if (!showTime) {
                      applySelection(todayStr, draftHour, draftMinute);
                    }
                  }}
                >
                  {t.todayLabel}
                </Button>
                <Button
                  type="button"
                  size="sm"
                  onClick={() => applySelection(draftDate, draftHour, draftMinute)}
                >
                  {isPt ? "Confirmar" : "Confirm"}
                </Button>
              </div>
            </div>
          )}

          {pickerMode === "clock" && (
            <div className="space-y-4">
              <div className="flex items-center justify-center gap-3 rounded-lg border border-border bg-muted/30 py-3 font-mono text-2xl font-bold tabular-nums">
                <span>
                  {is12h
                    ? String(draftHour % 12 === 0 ? 12 : draftHour % 12).padStart(2, "0")
                    : String(draftHour).padStart(2, "0")}
                </span>
                <span className="text-muted-foreground">:</span>
                <span>{String(draftMinute).padStart(2, "0")}</span>
                {is12h && (
                  <span className="ml-1 text-base font-semibold text-muted-foreground">
                    {draftHour >= 12 ? "PM" : "AM"}
                  </span>
                )}
              </div>

              <div className="space-y-1.5">
                <p className="text-[11px] font-semibold uppercase tracking-wide text-muted-foreground">
                  {isPt ? "Hora" : "Hour"}
                </p>
                <div className="grid grid-cols-6 gap-1">
                  {HOURS.map((h) => (
                    <button
                      key={h}
                      type="button"
                      onClick={() => setDraftHour(h)}
                      className={`inline-flex h-9 cursor-pointer items-center justify-center rounded-md font-mono text-xs font-semibold transition-colors ${
                        draftHour === h
                          ? "bg-primary text-primary-foreground shadow-xs"
                          : "border border-border/70 bg-background hover:bg-accent"
                      }`}
                    >
                      {String(h).padStart(2, "0")}
                    </button>
                  ))}
                </div>
              </div>

              <div className="space-y-1.5">
                <div className="flex items-center justify-between gap-2">
                  <p className="text-[11px] font-semibold uppercase tracking-wide text-muted-foreground">
                    {isPt ? "Minuto" : "Minute"}
                  </p>
                  <div className="flex items-center gap-1">
                    <Button
                      type="button"
                      variant="outline"
                      size="sm"
                      className="h-7 w-7 p-0"
                      aria-label={isPt ? "Diminuir minuto" : "Decrease minute"}
                      onClick={() => setDraftMinute((m) => (m + 59) % 60)}
                    >
                      <Minus className="h-3.5 w-3.5" />
                    </Button>
                    <Button
                      type="button"
                      variant="outline"
                      size="sm"
                      className="h-7 w-7 p-0"
                      aria-label={isPt ? "Aumentar minuto" : "Increase minute"}
                      onClick={() => setDraftMinute((m) => (m + 1) % 60)}
                    >
                      <Plus className="h-3.5 w-3.5" />
                    </Button>
                  </div>
                </div>
                <div className="grid grid-cols-6 gap-1">
                  {MINUTE_PRESETS.map((min) => (
                    <button
                      key={min}
                      type="button"
                      onClick={() => setDraftMinute(min)}
                      className={`inline-flex h-9 cursor-pointer items-center justify-center rounded-md font-mono text-xs font-semibold transition-colors ${
                        draftMinute === min
                          ? "bg-primary text-primary-foreground shadow-xs"
                          : "border border-border/70 bg-background hover:bg-accent"
                      }`}
                    >
                      {String(min).padStart(2, "0")}
                    </button>
                  ))}
                </div>
              </div>

              <div className="flex items-center justify-between gap-2 border-t border-border pt-3">
                <Button
                  type="button"
                  variant="outline"
                  size="sm"
                  onClick={() => {
                    const now = new Date();
                    setDraftHour(now.getHours());
                    setDraftMinute(now.getMinutes());
                  }}
                >
                  {isPt ? "Agora" : "Now"}
                </Button>
                <Button
                  type="button"
                  size="sm"
                  onClick={() => applySelection(draftDate, draftHour, draftMinute)}
                >
                  {isPt ? "Confirmar" : "Confirm"}
                </Button>
              </div>
            </div>
          )}
        </div>
      </ModalDialog>
    </div>
  );
}
