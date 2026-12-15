import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { fetchMonthlyAnalysis } from "@/lib/api";
import { useAuth } from "@/lib/auth-context";
import { getTranslations } from "@/lib/i18n";
import { formatCents } from "@/lib/money";

export function MonthlyAnalysisPage() {
  const { locale } = useAuth();
  const t = getTranslations(locale);
  const intlLocale = locale === "pt-BR" ? "pt-BR" : "en-US";

  const [month, setMonth] = useState("2027-02");

  const analysisQuery = useQuery({
    queryKey: ["monthly_analysis", month],
    queryFn: () => fetchMonthlyAnalysis(month),
  });

  const data = analysisQuery.data;

  return (
    <main className="mx-auto max-w-5xl space-y-6 px-4 py-8">
      <Card>
        <CardHeader className="flex flex-row items-center justify-between gap-4">
          <CardTitle>{t.analysisTitle}</CardTitle>
          <div className="flex items-center gap-2">
            <Label htmlFor="ma-month">{t.dateLabel}</Label>
            <Input
              id="ma-month"
              type="month"
              className="w-44"
              value={month}
              onChange={(e) => setMonth(e.target.value)}
            />
          </div>
        </CardHeader>
        <CardContent className="space-y-6">
          {data && (
            <>
              <div className="grid gap-4 sm:grid-cols-3">
                <div className="rounded-md border border-border p-4">
                  <div className="text-xs text-muted-foreground">{t.incomeLabel}</div>
                  <div className="text-xl font-semibold">
                    {formatCents(data.income.total, intlLocale)}
                  </div>
                </div>
                <div className="rounded-md border border-border p-4">
                  <div className="text-xs text-muted-foreground">{t.outcomeLabel}</div>
                  <div className="text-xl font-semibold">
                    {formatCents(data.outcome.total, intlLocale)}
                  </div>
                </div>
                <div className="rounded-md border border-border p-4">
                  <div className="text-xs text-muted-foreground">{t.netLabel}</div>
                  <div className="text-xl font-semibold">{formatCents(data.net, intlLocale)}</div>
                </div>
              </div>

              <div className="grid gap-4 sm:grid-cols-2">
                <div className="space-y-2">
                  <h3 className="text-sm font-semibold">{t.incomeLabel}</h3>
                  <ul className="divide-y divide-border rounded-md border border-border text-sm">
                    {data.income.categories.map((bucket) => (
                      <li key={bucket.key} className="flex items-center justify-between p-2">
                        <span>{bucket.label}</span>
                        <span>{formatCents(bucket.amount, intlLocale)}</span>
                      </li>
                    ))}
                  </ul>
                </div>
                <div className="space-y-2">
                  <h3 className="text-sm font-semibold">{t.outcomeLabel}</h3>
                  <ul className="divide-y divide-border rounded-md border border-border text-sm">
                    {data.outcome.categories.map((bucket) => (
                      <li key={bucket.key} className="flex items-center justify-between p-2">
                        <span>{bucket.label}</span>
                        <span>{formatCents(bucket.amount, intlLocale)}</span>
                      </li>
                    ))}
                  </ul>
                </div>
              </div>
            </>
          )}
        </CardContent>
      </Card>
    </main>
  );
}
