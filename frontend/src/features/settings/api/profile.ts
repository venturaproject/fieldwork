import type { Branch } from "@/domain/branch";
import type { SettingsSession } from "@/features/settings/model/settings-session";

async function put<T>(branch: Branch, path: string, body: unknown): Promise<T> {
  const response = await fetch(`/agent/${branch.id}/api/v1${path}`, {
    method: "PUT",
    headers: { "content-type": "application/json" },
    body: JSON.stringify(body),
  });
  if (!response.ok) {
    const message = await response.text().catch(() => "");
    throw new Error(message || `Request failed (${response.status})`);
  }
  return response.json() as Promise<T>;
}

export function saveAvatar(branch: Branch, avatar: string | null) {
  return put<SettingsSession>(branch, "/auth/avatar", { avatar });
}

export function savePreferences(
  branch: Branch,
  preferences: SettingsSession["user"]["preferences"],
) {
  return put<SettingsSession>(branch, "/auth/preferences", preferences);
}
