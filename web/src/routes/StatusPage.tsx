import { useQuery } from "@tanstack/react-query";
import { RefreshCw } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { fetchApiContract, fetchHealth, fetchReadiness } from "@/lib/api";

export function StatusPage() {
  const healthQuery = useQuery({
    queryKey: ["health"],
    queryFn: fetchHealth,
  });

  const readinessQuery = useQuery({
    queryKey: ["readiness"],
    queryFn: fetchReadiness,
  });

  const contractQuery = useQuery({
    queryKey: ["api-contract"],
    queryFn: fetchApiContract,
  });

  const refreshAll = () => {
    void healthQuery.refetch();
    void readinessQuery.refetch();
    void contractQuery.refetch();
  };

  return (
    <main className="mx-auto flex min-h-screen max-w-3xl flex-col justify-center gap-6 px-4 py-12">
      <div className="flex items-center justify-between">
        <div>
          <h1 className="text-2xl font-bold tracking-tight">Finance — Orochimaru Core</h1>
          <p className="text-sm text-muted-foreground">
            Rust Axum + PostgreSQL API paired with React + Tauri
          </p>
        </div>
        <Button variant="outline" size="sm" onClick={refreshAll}>
          <RefreshCw className="h-4 w-4" />
          Refresh
        </Button>
      </div>

      <div className="grid gap-4 sm:grid-cols-2">
        <Card>
          <CardHeader className="flex flex-row items-center justify-between space-y-0 pb-2">
            <CardTitle>API Liveness</CardTitle>
            <Badge variant={healthQuery.isError ? "destructive" : "default"}>
              {healthQuery.isLoading
                ? "Checking"
                : healthQuery.isError
                  ? "Offline"
                  : healthQuery.data?.status}
            </Badge>
          </CardHeader>
          <CardContent className="text-sm text-muted-foreground">
            {healthQuery.data ? (
              <dl className="space-y-1">
                <div>Service: {healthQuery.data.service}</div>
                <div>Environment: {healthQuery.data.env}</div>
                <div>Version: {healthQuery.data.version}</div>
              </dl>
            ) : (
              <span>Waiting for /api/v1/health response</span>
            )}
          </CardContent>
        </Card>

        <Card>
          <CardHeader className="flex flex-row items-center justify-between space-y-0 pb-2">
            <CardTitle>PostgreSQL Readiness</CardTitle>
            <Badge variant={readinessQuery.isError ? "destructive" : "secondary"}>
              {readinessQuery.isLoading
                ? "Checking"
                : readinessQuery.isError
                  ? "Unavailable"
                  : readinessQuery.data?.status}
            </Badge>
          </CardHeader>
          <CardContent className="text-sm text-muted-foreground">
            {readinessQuery.data ? (
              <span>Database: {readinessQuery.data.database}</span>
            ) : (
              <span>Waiting for /api/v1/health/ready response</span>
            )}
          </CardContent>
        </Card>
      </div>

      {contractQuery.data?.features && (
        <Card>
          <CardHeader className="flex flex-row items-center justify-between space-y-0 pb-2">
            <CardTitle>Runtime Contract</CardTitle>
            <Badge variant="secondary">
              {contractQuery.data.features.embedded_spa ? "Embedded SPA" : "External SPA"}
            </Badge>
          </CardHeader>
          <CardContent className="text-sm text-muted-foreground">
            <p>
              Models: {(contractQuery.data.supported_fiscal_models ?? []).join(", ")} | Locales:{" "}
              {(contractQuery.data.supported_locales ?? []).join(", ")} | Worker:{" "}
              {contractQuery.data.features.background_worker ? "Active" : "Disabled"}
            </p>
          </CardContent>
        </Card>
      )}
    </main>
  );
}
