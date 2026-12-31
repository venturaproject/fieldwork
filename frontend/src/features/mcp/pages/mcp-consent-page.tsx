import { useEffect, useState } from "react";
import { Link, useSearchParams } from "react-router-dom";
import { ArrowLeft, Check, ShieldCheck } from "lucide-react";
import { useLanguage } from "@/i18n/language";
import { Button } from "@/shared/ui/button";
import { Card, CardContent, CardDescription, CardFooter, CardHeader, CardTitle } from "@/shared/ui/card";
import { Separator } from "@/shared/ui/separator";

type ConsentDetails = { client_name: string; user_email: string; scopes: string[] };

export default function McpConsentPage() {
  const [params] = useSearchParams();
  const { t } = useLanguage();
  const branch = params.get("branch") ?? "";
  const requestId = params.get("request_id") ?? "";
  const csrf = params.get("csrf") ?? "";
  const [details, setDetails] = useState<ConsentDetails | null>(null);
  const [error, setError] = useState("");

  useEffect(() => {
    if (!/^[a-zA-Z0-9_-]{1,64}$/.test(branch)
      || !/^[0-9a-f-]{36}$/i.test(requestId)
      || !/^[a-f0-9]{64}$/.test(csrf)) {
      setError(t("mcpConsentInvalid"));
      return;
    }
    const query = new URLSearchParams({ request_id: requestId, csrf });
    fetch(`/agent/${branch}/api/oauth/authorize/details?${query}`, {
      credentials: "include",
      cache: "no-store",
    })
      .then(async (response) => {
        if (response.status === 401) {
          const next = `/oauth/consent?branch=${encodeURIComponent(branch)}&request_id=${encodeURIComponent(requestId)}&csrf=${encodeURIComponent(csrf)}`;
          window.location.replace(`/login?branch=${encodeURIComponent(branch)}&next=${encodeURIComponent(next)}`);
          throw new Error(t("mcpConsentLogin"));
        }
        if (!response.ok) throw new Error(t("mcpConsentLoadFailed"));
        return response.json() as Promise<ConsentDetails>;
      })
      .then(setDetails)
      .catch((reason: Error) => setError(reason.message));
  }, [branch, requestId, csrf, t]);

  const endpoint = `/agent/${branch}/api/oauth/authorize/decision`;
  return (
    <main className="min-h-screen bg-background px-4 py-8 text-foreground sm:py-14">
      <div className="mx-auto max-w-2xl">
        <header className="mb-8 flex items-center justify-between">
          <Link to={`/admin?branch=${encodeURIComponent(branch)}`} className="flex items-center gap-3 font-semibold tracking-tight">
            <img src="/favicon.svg" alt="" className="h-9 w-9" /><span>{t("appName")}</span>
          </Link>
        </header>
        <Card className="overflow-hidden">
          <CardHeader className="border-b bg-muted/30 px-6 py-7 sm:px-8">
            <div className="mb-3 flex h-11 w-11 items-center justify-center rounded-xl border bg-background text-primary">
              <ShieldCheck aria-hidden="true" />
            </div>
            <CardTitle className="text-2xl">{t("mcpConsentTitle")}</CardTitle>
            <CardDescription>{t("mcpConsentDescription")}</CardDescription>
          </CardHeader>
          <CardContent className="space-y-6 px-6 py-7 sm:px-8">
            {error && <div role="alert" className="rounded-md border border-destructive/30 bg-destructive/5 p-3 text-sm text-destructive">{error}</div>}
            {!details && !error && <p className="text-sm text-muted-foreground">{t("checkingSession")}</p>}
            {details && <>
              <section>
                <p className="text-sm text-muted-foreground">{t("mcpConsentClientLabel")}</p>
                <h2 className="mt-1 text-lg font-semibold">{details.client_name}</h2>
                <p className="text-sm text-muted-foreground">{t("mcpConsentAccount")} {details.user_email}</p>
              </section>
              <Separator />
              <section>
                <h3 className="mb-3 text-sm font-medium">{t("mcpConsentPermissions")}</h3>
                <div className="flex gap-3 rounded-lg border p-4">
                  <Check className="mt-0.5 size-4 shrink-0 text-primary" />
                  <div>
                    <p className="text-sm font-medium">{t("mcpConsentReadTitle")}</p>
                    <p className="mt-1 text-sm text-muted-foreground">{t("mcpConsentReadDescription")}</p>
                    {details.scopes.map((scope) => <code key={scope} className="mt-2 mr-2 inline-block text-xs">{scope}</code>)}
                  </div>
                </div>
              </section>
              <p className="text-xs leading-relaxed text-muted-foreground">{t("mcpConsentRevokeNote")}</p>
            </>}
          </CardContent>
          {details && <CardFooter className="border-t bg-muted/20 px-6 py-5 sm:px-8">
            <form method="post" action={endpoint} className="flex w-full flex-col-reverse gap-2 sm:flex-row sm:justify-end">
              <input type="hidden" name="request_id" value={requestId} />
              <input type="hidden" name="csrf" value={csrf} />
              <Button type="submit" variant="outline" name="decision" value="deny">{t("mcpConsentCancel")}</Button>
              <Button type="submit" name="decision" value="approve">{t("mcpConsentApprove")}</Button>
            </form>
          </CardFooter>}
          <div className="border-t px-6 py-4 text-xs text-muted-foreground sm:px-8">
            <Link to={`/admin?branch=${encodeURIComponent(branch)}`} className="inline-flex items-center gap-1 hover:text-foreground"><ArrowLeft size={13} />{t("mcpConsentBack")}</Link>
          </div>
        </Card>
      </div>
    </main>
  );
}
