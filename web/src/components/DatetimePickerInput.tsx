import { Calendar, Clock } from "lucide-react";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { useAuth } from "@/lib/auth-context";
import { getTranslations } from "@/lib/i18n";
import { todayIsoDate } from "@/lib/money";

function currentLocalTimeHHMM(): string {
  const now = new Date();
  return `${String(now.getHours()).padStart(2, "0")}:${String(now.getMinutes()).padStart(2, "0")}`;
}

export function DatetimePickerInput({
  id,
  label,
  value,
  onChange,
  required = false,
  showTime = false,
}: {
  id: string;
  label: string;
  value: string;
  onChange: (next: string) => void;
  required?: boolean;
  showTime?: boolean;
}) {
  const { locale } = useAuth();
  const isPt = locale === "pt-BR";
  const t = getTranslations(locale);

  const datePart = value.split("T")[0] ?? "";
  const timePart = value.split("T")[1]?.slice(0, 5) || currentLocalTimeHHMM();

  return (
    <div className="space-y-1">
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
      <div className={showTime ? "flex items-center gap-2" : "relative flex items-center"}>
        <div className="relative flex flex-1 items-center">
          <Calendar className="pointer-events-none absolute left-2.5 h-3.5 w-3.5 text-muted-foreground" />
          <Input
            id={id}
            type="date"
            value={datePart}
            onChange={(e) => {
              const nextDate = e.target.value;
              onChange(showTime ? `${nextDate}T${timePart}` : nextDate);
            }}
            required={required}
            className="pl-8"
          />
        </div>
        {showTime && (
          <div className="relative flex w-32 shrink-0 items-center">
            <Clock className="pointer-events-none absolute left-2.5 h-3.5 w-3.5 text-muted-foreground" />
            <Input
              id={`${id}-time`}
              type="time"
              aria-label={isPt ? "Hora" : "Time"}
              value={timePart}
              onChange={(e) => {
                const nextTime = e.target.value || "00:00";
                onChange(`${datePart || todayIsoDate()}T${nextTime}`);
              }}
              required={required}
              className="pl-8 font-mono"
            />
          </div>
        )}
      </div>
    </div>
  );
}
