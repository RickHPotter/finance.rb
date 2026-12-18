import { Calendar, Clock } from "lucide-react";
import { useEffect, useState } from "react";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { useAuth } from "@/lib/auth-context";
import { getTranslations } from "@/lib/i18n";
import { todayIsoDate } from "@/lib/money";

const VALID_24H_TIME_RE = /^([01]\d|2[0-3]):([0-5]\d)$/;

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
  const { locale } = useAuth();
  const isPt = locale === "pt-BR";
  const t = getTranslations(locale);

  const [defaultTime] = useState(() => currentLocalTimeHHMM());
  const datePart = value.split("T")[0] ?? "";
  const explicitTime = value.split("T")[1]?.slice(0, 5) ?? "";
  const hasExplicitTime = Boolean(explicitTime);
  const timePart = explicitTime || defaultTime;
  const [timeDraft, setTimeDraft] = useState(timePart);

  useEffect(() => {
    setTimeDraft(timePart);
  }, [timePart]);

  useEffect(() => {
    if (showTime && datePart && !hasExplicitTime) {
      onChange(`${datePart}T${timePart}`);
    }
  }, [showTime, datePart, hasExplicitTime, timePart, onChange]);

  return (
    <div className="space-y-1">
      {!hideLabel && (
        <div className="flex items-center justify-between gap-2">
          <Label htmlFor={id}>{label}</Label>
          <button
            type="button"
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
          <Calendar className="pointer-events-none absolute left-2.5 h-3.5 w-3.5 text-muted-foreground" />
          <Input
            id={id}
            aria-label={hideLabel ? label : undefined}
            type="date"
            value={datePart}
            onChange={(e) => {
              const nextDate = e.target.value;
              onChange(showTime ? `${nextDate}T${timePart}` : nextDate);
            }}
            required={required}
            className="min-w-0 pl-8 pr-2"
          />
        </div>
        {showTime && (
          <div className="relative flex w-[5.25rem] shrink-0 items-center">
            <Clock className="pointer-events-none absolute left-2 h-3.5 w-3.5 text-muted-foreground" />
            <Input
              id={`${id}-time`}
              type="text"
              inputMode="numeric"
              maxLength={5}
              placeholder="HH:MM"
              aria-label={isPt ? "Hora" : "Time"}
              value={timeDraft}
              onFocus={(e) => e.currentTarget.select()}
              onChange={(e) => {
                const next = normalizeTimeDraft(e.target.value);
                setTimeDraft(next);
                if (VALID_24H_TIME_RE.test(next)) {
                  onChange(`${datePart || todayIsoDate()}T${next}`);
                }
              }}
              onBlur={() => {
                if (!VALID_24H_TIME_RE.test(timeDraft)) {
                  setTimeDraft(timePart);
                }
              }}
              required={required}
              className="pl-7 pr-1.5 font-mono"
            />
          </div>
        )}
      </div>
    </div>
  );
}
