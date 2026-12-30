import { useEffect, useRef, useState } from "react";
import { Link, useLocation, useNavigate } from "react-router-dom";
import { Camera, ChevronDown, GalleryVerticalEnd, Palette, SlidersHorizontal, UserRound } from "lucide-react";
import { useQueryClient } from "@tanstack/react-query";
import { useQuery } from "@tanstack/react-query";
import { toast } from "sonner";
import { Avatar, AvatarFallback, AvatarImage } from "@/shared/ui/avatar";
import { Badge } from "@/shared/ui/badge";
import { Button, buttonVariants } from "@/shared/ui/button";
import { Checkbox } from "@/shared/ui/checkbox";
import { Label } from "@/shared/ui/label";
import { RadioGroup, RadioGroupItem } from "@/shared/ui/radio-group";
import { ScrollArea } from "@/shared/ui/scroll-area";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/shared/ui/select";
import { cn } from "@/shared/lib/utils";
import { Separator } from "@/shared/ui/separator";
import { BranchSettingsForm } from "@/features/settings/components/branch-settings-form";
import { saveAvatar, savePreferences } from "@/features/settings/api/profile";
import type { Branch } from "@/domain/branch";
import type { SettingsSession } from "@/features/settings/model/settings-session";
import { roleLabel, useLanguage } from "@/i18n/language";
import { useTheme } from "@/shared/context/theme-context";
import { getIdentityCacheStatus } from "@/features/settings/api/account";

type ThemeValue = "light" | "dark" | "system";
type AppearanceValue = "comfortable" | "compact";

export default function SettingsPage({
  branch,
  session,
  authorizedBranches,
}: {
  branch: Branch;
  session: SettingsSession;
  authorizedBranches: Branch[];
}) {
  const { t, language } = useLanguage();
  const { pathname } = useLocation();
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const fileRef = useRef<HTMLInputElement>(null);
  const { theme, setTheme } = useTheme();
  const [avatar, setAvatar] = useState<string | null>(session.user.avatar ?? null);
  const [uploading, setUploading] = useState(false);
  const [savingPreferences, setSavingPreferences] = useState(false);
  const [error, setError] = useState("");
  const [font, setFont] = useState<"inter" | "manrope" | "system">(() => session.user.preferences.font ?? (localStorage.getItem("fieldwork-font") as "inter" | "manrope" | "system" | null) ?? "system");
  const density: AppearanceValue =
    session.user.preferences.density ?? (localStorage.getItem("fieldwork-density") === "compact" ? "compact" : "comfortable");
  const [displayItems, setDisplayItems] = useState<string[]>(
    () => session.user.preferences.items ?? ["recents", "home"],
  );
  const displayOptions = [
    { id: "recents", label: t("recents") },
    { id: "home", label: t("home") },
    { id: "applications", label: t("applications") },
    { id: "desktop", label: t("desktop") },
    { id: "downloads", label: t("downloads") },
    { id: "documents", label: t("documents") },
  ] as const;
  const appearance = pathname.endsWith("/appearance");
  const display = pathname.endsWith("/display");
  const application = pathname.endsWith("/application");
  const profile = pathname.endsWith("/profile") || (!appearance && !display && !application);
  const identityCache = useQuery({
    queryKey: ["identity-cache-status", branch.id],
    queryFn: () => getIdentityCacheStatus(branch),
    enabled: profile,
    refetchInterval: 30_000,
  });
  const sectionName = profile ? t("profile") : display ? t("display") : application ? t("applicationSettings") : t("appearance");
  const sections = [
    { href: "/admin/settings", label: t("profile"), icon: <UserRound size={18} /> },
    { href: "/admin/settings/appearance", label: t("appearance"), icon: <Palette size={18} /> },
    { href: "/admin/settings/display", label: t("display"), icon: <GalleryVerticalEnd size={18} /> },
    ...(session.roles.includes("branch_admin")
      ? [{ href: "/admin/settings/application", label: t("applicationSettings"), icon: <SlidersHorizontal size={18} /> }]
      : []),
  ];
  const initials = session.user.name.split(/\s+/).filter(Boolean).slice(0, 2).map((part) => part[0]).join("").toUpperCase();

  useEffect(() => {
    setTheme(session.user.preferences.theme);
  }, [session.user.preferences.theme]);

  useEffect(() => {
    const root = document.documentElement;
    root.dataset.density = density;
    root.style.fontFamily = font === "system" ? "" : font === "manrope" ? "Manrope, ui-sans-serif, sans-serif" : "Inter, ui-sans-serif, sans-serif";
    localStorage.setItem("fieldwork-font", font);
    localStorage.setItem("fieldwork-density", density);
  }, [density, font]);

  async function persistPreferences(nextTheme: ThemeValue, nextFont: string, nextDensity: AppearanceValue) {
    setSavingPreferences(true);
    try {
      await savePreferences(branch, {
        theme: nextTheme,
        font: nextFont as "inter" | "manrope" | "system",
        density: nextDensity,
        items: displayItems,
      });
      setError("");
      toast.success(t(appearance ? "appearanceSaved" : "displaySettingsSaved"));
      await queryClient.invalidateQueries({ queryKey: ["session", branch.id] });
    } catch {
      setError(t("preferencesSaveFailed"));
      toast.error(t(appearance ? "preferencesSaveFailed" : "somethingWentWrong"));
    } finally {
      setSavingPreferences(false);
    }
  }

  async function handleAvatar(event: React.ChangeEvent<HTMLInputElement>) {
    const file = event.target.files?.[0];
    if (!file) return;
    if (!["image/png", "image/jpeg", "image/webp"].includes(file.type) || file.size > 1_000_000) {
      setError(t("avatarValidation"));
      toast.error(t("avatarValidation"));
      event.target.value = "";
      return;
    }
    setError("");
    setUploading(true);
    const reader = new FileReader();
    reader.onload = async () => {
      try {
        const data = String(reader.result);
        await saveAvatar(branch, data);
        setAvatar(data);
        toast.success(t("avatarUpdated"));
        await queryClient.invalidateQueries({ queryKey: ["session", branch.id] });
      } catch {
        setError(t("avatarSaveFailed"));
        toast.error(t("somethingWentWrong"));
      } finally {
        setUploading(false);
        event.target.value = "";
      }
    };
    reader.onerror = () => {
      setError(t("avatarSaveFailed"));
      toast.error(t("somethingWentWrong"));
      setUploading(false);
    };
    reader.readAsDataURL(file);
  }

  function chooseTheme(value: ThemeValue) {
    setTheme(value);
  }

  return (
    <main className="space-y-0.5">
      <header className="space-y-1">
        <h1 className="text-2xl font-bold tracking-tight md:text-3xl">{t("settings")}</h1>
        <p className="text-muted-foreground">{t("settingsDescription")}</p>
      </header>
      <Separator className="my-4 lg:my-6" />
      <div className="flex flex-1 flex-col space-y-2 overflow-hidden md:space-y-2 lg:flex-row lg:space-x-12 lg:space-y-0">
        <aside className="top-0 lg:sticky lg:w-1/5">
          <div className="p-1 md:hidden">
            <Select value={pathname} onValueChange={(path) => navigate(`${path}?branch=${branch.id}`)}>
              <SelectTrigger className="h-12 sm:w-48">
                <SelectValue placeholder={t("settings")} />
              </SelectTrigger>
              <SelectContent>
                {sections.map((item) => (
                  <SelectItem key={item.href} value={item.href}>
                    <div className="flex gap-x-4 px-2 py-1">
                      <span className="scale-125">{item.icon}</span>
                      <span className="text-md">{item.label}</span>
                    </div>
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          </div>
          <ScrollArea type="always" className="hidden min-w-40 w-full bg-background px-1 py-2 md:block">
            <nav className="flex space-x-2 py-1 lg:flex-col lg:space-x-0 lg:space-y-1" aria-label={t("settingsSections")}>
              {sections.map((item) => (
                <Link
                  key={item.href}
                  to={`${item.href}?branch=${branch.id}`}
                  className={cn(
                    buttonVariants({ variant: "ghost" }),
                    pathname === item.href
                      ? "bg-muted hover:bg-muted"
                      : "hover:bg-transparent hover:underline",
                    "justify-start",
                  )}
                >
                  <span className="mr-2">{item.icon}</span>
                  {item.label}
                </Link>
              ))}
            </nav>
          </ScrollArea>
        </aside>
        <div className="flex w-full overflow-y-hidden p-1 pr-4">
          <div className="flex flex-1 flex-col">
            <div className="flex-none">
              <h3 className="text-lg font-medium">{sectionName}</h3>
              <p className="text-sm text-muted-foreground">
                {profile ? t("profileDescription") : appearance ? t("appearanceDescription") : display ? t("displayDescription") : t("branchesDescription")}
              </p>
            </div>
            <Separator className="my-4 flex-none" />
            <ScrollArea className="faded-bottom -mx-4 flex-1 scroll-smooth px-4 md:pb-16">
              <div className="lg:max-w-xl -mx-1 px-1.5">
                {profile ? (
            <div className="max-w-2xl space-y-7">
              <div className="flex items-center gap-5">
                <div className="relative">
                  <Avatar className="size-20">
                    <AvatarImage src={avatar ?? undefined} alt={session.user.name} />
                    <AvatarFallback className="text-lg">{initials || "U"}</AvatarFallback>
                  </Avatar>
                  <Button type="button" size="icon" className="absolute -bottom-1 -right-1 size-8 rounded-full" aria-label={t("changeAvatar")} onClick={() => fileRef.current?.click()} disabled={uploading}>
                    <Camera className="size-4" />
                  </Button>
                  <input ref={fileRef} type="file" accept="image/png,image/jpeg,image/webp" className="hidden" onChange={handleAvatar} />
                </div>
                <div>
                  <p className="font-medium">{session.user.name}</p>
                  <p className="text-sm text-muted-foreground">{uploading ? t("uploadingAvatar") : t("avatarHint")}</p>
                </div>
              </div>
              {error && <p role="alert" className="text-sm text-destructive">{error}</p>}
              <div className="space-y-3">
                {[[t("fullName"), session.user.name], [t("email"), session.user.email], [t("branch"), branch.name]].map(([label, value]) => (
                  <div key={label} className="rounded-md border bg-muted/30 px-4 py-3">
                    <p className="text-xs text-muted-foreground">{label}</p>
                    <p className="text-sm font-medium">{value}</p>
                  </div>
                ))}
                <div className="rounded-md border bg-muted/30 px-4 py-3">
                  <p className="mb-2 text-xs text-muted-foreground">{t("roles")}</p>
                  <div className="flex flex-wrap gap-1">{session.roles.map((role) => <Badge variant="secondary" key={role}>{roleLabel(role, t)}</Badge>)}</div>
                </div>
                {authorizedBranches.length > 1 && (
                  <div className="rounded-md border bg-muted/30 px-4 py-3">
                    <p className="mb-2 text-xs text-muted-foreground">{t("authorizedBranches")}</p>
                    <div className="grid gap-2 sm:grid-cols-2">
                      {authorizedBranches.map((authorizedBranch) => (
                        <div key={authorizedBranch.id} className="flex items-center justify-between gap-2 rounded-md border bg-background px-3 py-2">
                          <div className="min-w-0">
                            <p className="truncate text-sm font-medium">{authorizedBranch.name}</p>
                            <p className="text-xs text-muted-foreground">{authorizedBranch.city}</p>
                          </div>
                          {authorizedBranch.id === branch.id ? (
                            <Badge variant="secondary">{t("currentBranch")}</Badge>
                          ) : (
                            <Button asChild size="sm" variant="outline">
                              <Link to={`/admin?branch=${authorizedBranch.id}`}>{t("switchBranch")}</Link>
                            </Button>
                          )}
                        </div>
                      ))}
                    </div>
                    <p className="mt-2 text-xs text-muted-foreground">{t("branchAccessProfileHint")}</p>
                  </div>
                )}
                <div className="rounded-md border bg-muted/30 px-4 py-3">
                  <p className="text-xs text-muted-foreground">{t("identityCacheFreshness")}</p>
                  {identityCache.isPending ? (
                    <p className="mt-1 text-sm">{t("checkingStatus")}</p>
                  ) : identityCache.isError || !identityCache.data ? (
                    <p className="mt-1 text-sm text-muted-foreground">{t("identityCacheUnavailable")}</p>
                  ) : (
                    <>
                      <p className={`mt-1 text-sm font-medium ${identityCache.data.age_seconds !== null && identityCache.data.age_seconds > identityCache.data.max_age_seconds ? "text-amber-700 dark:text-amber-400" : "text-emerald-700 dark:text-emerald-400"}`}>
                        {identityCache.data.age_seconds !== null && identityCache.data.age_seconds > identityCache.data.max_age_seconds ? t("identityCacheStale") : t("identityCacheFresh")}
                      </p>
                      <p className="mt-1 text-xs text-muted-foreground">
                        {t("lastIdentityRefresh")}: {identityCache.data.last_synced_at
                          ? new Intl.DateTimeFormat(language, { dateStyle: "medium", timeStyle: "short" }).format(new Date(identityCache.data.last_synced_at))
                          : t("never")}
                      </p>
                      <p className="mt-1 text-xs text-muted-foreground">{t("identityCacheRevocationHint")}</p>
                    </>
                  )}
                </div>
              </div>
              <p className="text-xs text-muted-foreground">{t("profileManagedByAdmin")}</p>
            </div>
                ) : appearance ? (
            <div className="max-w-2xl space-y-8">
              <div className="space-y-3">
                <div className="space-y-2">
                  <Label>{t("font")}</Label>
                  <div className="relative w-max">
                    <select
                      value={font}
                      onChange={(event) => setFont(event.target.value as "inter" | "manrope" | "system")}
                      className={cn(buttonVariants({ variant: "outline" }), "w-[200px] appearance-none font-normal")}
                    >
                      <option value="inter">{t("fontInter")}</option>
                      <option value="manrope">{t("fontManrope")}</option>
                      <option value="system">{t("system")}</option>
                    </select>
                    <ChevronDown className="pointer-events-none absolute right-3 top-2.5 size-4 opacity-50" />
                  </div>
                  <p className="text-sm text-muted-foreground">{t("fontDescription")}</p>
                </div>
                {error && <p role="alert" className="text-sm text-destructive">{error}</p>}
                <div className="space-y-2">
                  <Label>{t("theme")}</Label>
                  <p className="text-sm text-muted-foreground">{t("themeDescription")}</p>
                  <RadioGroup
                    value={theme}
                    onValueChange={(value) => chooseTheme(value as ThemeValue)}
                    className="grid max-w-lg grid-cols-3 gap-4 pt-2"
                  >
                    <Label className="cursor-pointer [&:has([data-state=checked])>div]:border-primary">
                      <RadioGroupItem value="light" className="sr-only" />
                      <div className="items-center rounded-md border-2 border-muted p-1 hover:border-accent">
                        <div className="space-y-2 rounded-sm bg-[#ecedef] p-2">
                          <div className="space-y-2 rounded-md bg-white p-2 shadow-sm">
                            <div className="h-2 w-[80px] rounded-lg bg-[#ecedef]" />
                            <div className="h-2 w-[100px] rounded-lg bg-[#ecedef]" />
                          </div>
                          <div className="flex items-center space-x-2 rounded-md bg-white p-2 shadow-sm">
                            <div className="size-4 rounded-full bg-[#ecedef]" />
                            <div className="h-2 w-[100px] rounded-lg bg-[#ecedef]" />
                          </div>
                        </div>
                      </div>
                      <span className="block w-full p-2 text-center text-sm font-normal">{t("light")}</span>
                    </Label>
                    <Label className="cursor-pointer [&:has([data-state=checked])>div]:border-primary">
                      <RadioGroupItem value="dark" className="sr-only" />
                      <div className="items-center rounded-md border-2 border-muted bg-popover p-1 hover:bg-accent hover:text-accent-foreground">
                        <div className="space-y-2 rounded-sm bg-slate-950 p-2">
                          <div className="space-y-2 rounded-md bg-slate-800 p-2 shadow-sm">
                            <div className="h-2 w-[80px] rounded-lg bg-slate-400" />
                            <div className="h-2 w-[100px] rounded-lg bg-slate-400" />
                          </div>
                          <div className="flex items-center space-x-2 rounded-md bg-slate-800 p-2 shadow-sm">
                            <div className="size-4 rounded-full bg-slate-400" />
                            <div className="h-2 w-[100px] rounded-lg bg-slate-400" />
                          </div>
                        </div>
                      </div>
                      <span className="block w-full p-2 text-center text-sm font-normal">{t("dark")}</span>
                    </Label>
                    <Label className="cursor-pointer [&:has([data-state=checked])>div]:border-primary">
                      <RadioGroupItem value="system" className="sr-only" />
                      <div className="items-center rounded-md border-2 border-muted p-1 hover:border-accent">
                        <div className="space-y-2 rounded-sm bg-[#ecedef] p-2">
                          <div className="space-y-2 rounded-md bg-gradient-to-r from-white to-slate-800 p-2 shadow-sm">
                            <div className="h-2 w-[80px] rounded-lg bg-slate-400" />
                            <div className="h-2 w-[100px] rounded-lg bg-slate-400" />
                          </div>
                          <div className="flex items-center space-x-2 rounded-md bg-gradient-to-r from-white to-slate-800 p-2 shadow-sm">
                            <div className="size-4 rounded-full bg-slate-400" />
                            <div className="h-2 w-[100px] rounded-lg bg-slate-400" />
                          </div>
                        </div>
                      </div>
                      <span className="block w-full p-2 text-center text-sm font-normal">{t("system")}</span>
                    </Label>
                  </RadioGroup>
                </div>
                <Button type="button" onClick={() => void persistPreferences(theme, font, density)} disabled={savingPreferences}>
                  {savingPreferences ? t("saving") : t("updatePreferences")}
                </Button>
              </div>
            </div>
                ) : application ? (
                  <BranchSettingsForm branch={branch} />
                ) : (
            <form
              onSubmit={(event) => {
                event.preventDefault();
                if (displayItems.length === 0) {
                  toast.error(t("selectAtLeastOneItem"));
                  return;
                }
                void persistPreferences(theme, font, density);
              }}
              className="max-w-xl space-y-8"
            >
              <div className="space-y-4">
                <div className="mb-4">
                  <Label className="text-base">{t("sidebar")}</Label>
                  <p className="text-sm text-muted-foreground">{t("sidebarDescription")}</p>
                </div>
                {displayOptions.map((item) => (
                  <div key={item.id} className="flex flex-row items-start space-x-3 space-y-0">
                    <Checkbox
                      id={`display-${item.id}`}
                      checked={displayItems.includes(item.id)}
                      onCheckedChange={(checked) => setDisplayItems((current) =>
                        checked
                          ? [...current, item.id]
                          : current.filter((value) => value !== item.id),
                      )}
                    />
                    <Label htmlFor={`display-${item.id}`} className="font-normal">
                      {item.label}
                    </Label>
                  </div>
                ))}
              </div>
              <Button type="submit" disabled={savingPreferences}>
                {savingPreferences ? t("saving") : t("updateDisplay")}
              </Button>
            </form>
                )}
              </div>
            </ScrollArea>
          </div>
        </div>
      </div>
    </main>
  );
}
