import { useEffect, useState } from "react";
import { Check, Copy, ShieldCheck, Waypoints } from "lucide-react";
import type { Branch } from "@/domain/branch";
import { useLanguage } from "@/i18n/language";
import { Button } from "@/shared/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/shared/ui/card";

export default function McpPage({ branch }: { branch: Branch }) {
  const { t } = useLanguage();
  const [copied, setCopied] = useState(false);
  const [endpoint, setEndpoint] = useState(`${window.location.origin}/agent/${branch.id}/api/mcp`);

  useEffect(() => {
    let active = true;
    fetch(`/agent/${branch.id}/.well-known/oauth-protected-resource`, { cache: "no-store" })
      .then(async (response) => {
        if (!response.ok) throw new Error("resource metadata unavailable");
        return response.json() as Promise<{ resource?: string }>;
      })
      .then((metadata) => {
        if (active && typeof metadata.resource === "string") setEndpoint(metadata.resource);
      })
      .catch(() => {
        if (active) setEndpoint(`${window.location.origin}/agent/${branch.id}/api/mcp`);
      });
    return () => { active = false; };
  }, [branch.id]);

  const copyEndpoint = async () => {
    try {
      await navigator.clipboard.writeText(endpoint);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1800);
    } catch {
      setCopied(false);
    }
  };

  return (
    <div className="mx-auto max-w-3xl space-y-6">
      <div>
        <p className="text-sm text-muted-foreground">{branch.name}</p>
        <h1 className="mt-1 flex items-center gap-2 text-2xl font-semibold">
          <Waypoints className="size-6 text-primary" />{t("mcpTitle")}
        </h1>
        <p className="mt-2 max-w-2xl text-sm text-muted-foreground">{t("mcpLandingDescription")}</p>
      </div>
      <Card>
        <CardHeader>
          <CardTitle>{t("mcpEndpointTitle")}</CardTitle>
          <CardDescription>{t("mcpEndpointHint")}</CardDescription>
        </CardHeader>
        <CardContent className="flex flex-col gap-3 sm:flex-row">
          <code className="min-w-0 flex-1 overflow-x-auto rounded-md border bg-muted/40 px-3 py-2 text-sm">{endpoint}</code>
          <Button variant="outline" onClick={copyEndpoint} className="shrink-0">
            {copied ? <Check className="mr-2 size-4" /> : <Copy className="mr-2 size-4" />}
            {copied ? t("mcpCopied") : t("mcpCopy")}
          </Button>
        </CardContent>
      </Card>
      <Card>
        <CardHeader>
          <CardTitle className="flex items-center gap-2"><ShieldCheck className="size-5" />{t("mcpSecurityTitle")}</CardTitle>
          <CardDescription>{t("mcpSecurityDescription")}</CardDescription>
        </CardHeader>
        <CardContent className="space-y-3 text-sm">
          <ul className="list-disc space-y-2 pl-5 text-muted-foreground">
            <li>{t("mcpReadOnly")}</li>
            <li>{t("mcpBranchScoped")} {branch.name}</li>
            <li>{t("mcpOAuthPkce")}</li>
            <li>{t("mcpPermissionNote")}</li>
          </ul>
          <div className="rounded-md border bg-muted/30 p-3">
            <p className="font-medium">{t("mcpConnectHeading")}</p>
            <p className="mt-1 text-muted-foreground">{t("mcpConnectInstructions")}</p>
          </div>
          <p className="text-xs text-muted-foreground">{t("mcpLocalWarning")}</p>
        </CardContent>
      </Card>
    </div>
  );
}
