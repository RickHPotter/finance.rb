import { Calendar } from "lucide-react";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { useAuth } from "@/lib/auth-context";
import { getTranslations } from "@/lib/i18n";
import { todayIsoDate } from "@/lib/money";

export function DatetimePickerInput({
  id,
  label,
  value,
  onChange,
  required = false,
}: {
  id: string;
  label: string;
  value: string;
  onChange: (next: string) => void;
  required?: boolean;
}) {
  const { locale } = useAuth();
  const t = getTranslations(locale);

  return (
    <div className="space-y-1">
      <div className="flex items-center justify-between gap-2">
        <Label htmlFor={id}>{label}</Label>
        <button
          type="button"
          onClick={() => onChange(todayIsoDate())}
          className="text-xs font-medium text-sky-600 hover:underline dark:text-sky-400"
        >
          {t.todayLabel}
        </button>
      </div>
      <div className="relative flex items-center">
        <Calendar className="pointer-events-none absolute left-2.5 h-3.5 w-3.5 text-muted-foreground" />
        <Input
          id={id}
          type="date"
          value={value}
          onChange={(e) => onChange(e.target.value)}
          required={required}
          className="pl-8"
        />
      </div>
    </div>
  );
}
