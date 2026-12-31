import { useMemo, useState } from "react";
import { zodResolver } from "@hookform/resolvers/zod";
import { useForm } from "react-hook-form";
import { z } from "zod";
import { useNavigate, useSearchParams } from "react-router-dom";
import { useQueryClient } from "@tanstack/react-query";
import { Check, ShieldCheck } from "lucide-react";
import type { Branch } from "@/domain/branch";
import { PasswordInput } from "@/shared/components/password-input";
import { Button } from "@/shared/ui/button";
import { Input } from "@/shared/ui/input";
import { Label } from "@/shared/ui/label";
import { loginAcrossBranches, rememberAuthorizedBranches } from "@/features/auth/api";
import { useLanguage } from "@/i18n/language";
import "@/features/auth/pages/login.css";

type LoginValues = { login: string; password: string };

export default function LoginPage({ branches }: { branches: Branch[] }) {
  const [params] = useSearchParams();
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const { language, toggleLanguage, t } = useLanguage();
  const [requestError, setRequestError] = useState("");
  const schema = useMemo(() => z.object({
    login: z.string().email(t("emailInvalid")),
    password: z.string().min(1, t("passwordRequired")),
  }), [t]);
  const {
    register,
    handleSubmit,
    formState: { errors, isSubmitting },
  } = useForm<LoginValues>({
    resolver: zodResolver(schema),
    defaultValues: { login: "", password: "" },
  });

  const submit = async (values: LoginValues) => {
    setRequestError("");
    try {
      const sessions = await loginAcrossBranches(branches, values.login, values.password);
      rememberAuthorizedBranches(sessions.map((item) => item.branch));
      for (const item of sessions) {
        queryClient.setQueryData(["session", item.branch.id], item.session);
      }
      const lastBranch = window.localStorage.getItem("fieldwork.lastBranch");
      const preferredBranch = params.get("branch") ?? lastBranch;
      const defaultBranch = sessions.find((item) => item.branch.id === preferredBranch) ?? sessions[0];
      enterBranch(defaultBranch);
    } catch (error) {
      setRequestError(error instanceof Error && error.message === "This account has no enabled branch access"
        ? t("noBranchAccess")
        : t("loginFailed"));
    }
  };

  const enterBranch = (selection: Awaited<ReturnType<typeof loginAcrossBranches>>[number]) => {
    window.localStorage.setItem("fieldwork.lastBranch", selection.branch.id);
    const next = params.get("next");
    const branchPath = `/agent/${encodeURIComponent(params.get("branch") ?? "")}/api/oauth/authorize`;
    const safeNext = next?.startsWith("/admin")
      || next?.startsWith("/oauth/consent")
      || next?.startsWith(branchPath);
    const target = safeNext ? new URL(next!, window.location.origin) : new URL("/admin", window.location.origin);
    target.searchParams.set("branch", selection.branch.id);
    navigate(`${target.pathname}${target.search}${target.hash}`, { replace: true });
  };

  return <main className="auth-shell">
    <section className="auth-brand-panel">
      <a href="/login" className="auth-brand-lockup" aria-label={t("appName")}>
        <span className="brand-icon"><ActivityMark /></span>
      </a>
      <div className="auth-brand-center">
        <div className="auth-symbol"><ActivityMark /></div>
        <p className="auth-eyebrow">{t("authEyebrow")}</p>
        <h1>{t("authHeadline")}</h1>
        <p className="auth-brand-description">{t("authDescription")}</p>
        <ul className="auth-points">
          <li><Check size={15} /> {t("authOffline")}</li>
          <li><Check size={15} /> {t("authReliable")}</li>
          <li><Check size={15} /> {t("authBranchAccess")}</li>
        </ul>
        <div className="auth-secure-note"><ShieldCheck size={14} /> {t("authSecure")}</div>
      </div>
      <small className="auth-copyright">© {new Date().getFullYear()} {t("appName")} · {t("authCopyrightOrg")}</small>
      <div className="auth-orbit orbit-one" /><div className="auth-orbit orbit-two" />
    </section>
    <section className="auth-form-side">
      <div className="auth-language">
        <span className="auth-welcome">{t("welcome")}</span>
        <Button type="button" variant="outline" size="sm" onClick={toggleLanguage} aria-label={t("changeLanguage")}>{language.toUpperCase()}</Button>
      </div>
      <div className="auth-card">
        <div className="auth-title">
          <span className="auth-mobile-mark"><ActivityMark /></span>
          <h2>{t("loginTitle")}</h2>
          <p>{t("loginDescription")}</p>
        </div>
        <form className="tenders-auth-form flex flex-col gap-4" onSubmit={handleSubmit(submit)} noValidate>
          <div className="flex flex-col gap-2">
            <Label htmlFor="login">{t("email")}</Label>
            <Input id="login" autoComplete="username" placeholder={t("emailPlaceholder")} aria-invalid={Boolean(errors.login)} {...register("login")} />
            {errors.login && <span className="text-xs text-destructive">{errors.login.message}</span>}
          </div>
          <div className="flex flex-col gap-2">
            <div className="flex items-center justify-between gap-3">
              <Label htmlFor="password">{t("password")}</Label>
              <span className="max-w-52 text-right text-[10px] text-muted-foreground">{t("accessHelp")}</span>
            </div>
            <PasswordInput id="password" autoComplete="current-password" placeholder={t("passwordPlaceholder")} aria-invalid={Boolean(errors.password)} disabled={isSubmitting} {...register("password")} />
            {errors.password && <span className="text-xs text-destructive">{errors.password.message}</span>}
          </div>
          {requestError && <div className="rounded-md border border-destructive/30 bg-destructive/5 px-3 py-2 text-sm text-destructive" role="alert">{requestError}</div>}
          <Button className="mt-1 w-full" size="lg" type="submit" disabled={isSubmitting}>
            {isSubmitting ? t("loginLoading") : t("loginSubmit")}
          </Button>
        </form>
        <p className="auth-card-footer">{t("cookieNote")}</p>
      </div>
    </section>
  </main>;
}

function ActivityMark() {
  return <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
    <path d="M3 12h4l3-8 4 16 3-8h4" />
  </svg>;
}
