import type { Branch } from "@/domain/branch";
import type { BranchRuntimeStatus } from "@/domain/branch-runtime-status";

export type AdminUser = {
  id: number;
  email: string;
  name: string;
  avatar: string | null;
  roles: string[];
  created_at: string;
};

export type AdminRole = {
  id: number;
  name: string;
  is_system: boolean;
  permissions: string[];
  users_count: number;
};

export type AdminPermission = {
  id: number;
  name: string;
  description: string;
  roles_count: number;
};

export type GlobalIdentityMembership = { branch_id: string; roles: string[] };
export type GlobalIdentity = {
  id: number;
  email: string;
  name: string;
  memberships: GlobalIdentityMembership[];
  created_at: string;
  has_other_memberships: boolean;
};
export type IdentityAuditEvent = {
  id: string;
  event_type: string;
  actor_email: string | null;
  actor_branch_id: string | null;
  target_email: string | null;
  detail: Record<string, unknown>;
  created_at: string;
};

const permissionI18n: Record<string, [string, string]> = {
  "work_orders:read": ["permWorkOrdersRead", "permWorkOrdersReadDescription"],
  "work_orders:create": ["permWorkOrdersCreate", "permWorkOrdersCreateDescription"],
  "sync:run": ["permSyncRun", "permSyncRunDescription"],
  "users:read": ["permUsersRead", "permUsersReadDescription"],
  "users:create": ["permUsersCreate", "permUsersCreateDescription"],
  "users:update": ["permUsersUpdate", "permUsersUpdateDescription"],
  "users:delete": ["permUsersDelete", "permUsersDeleteDescription"],
  "roles:read": ["permRolesRead", "permRolesReadDescription"],
  "roles:create": ["permRolesCreate", "permRolesCreateDescription"],
  "roles:update": ["permRolesUpdate", "permRolesUpdateDescription"],
  "roles:delete": ["permRolesDelete", "permRolesDeleteDescription"],
  "permissions:read": ["permPermissionsRead", "permPermissionsReadDescription"],
  "permissions:create": ["permPermissionsCreate", "permPermissionsCreateDescription"],
  "permissions:update": ["permPermissionsUpdate", "permPermissionsUpdateDescription"],
  "permissions:delete": ["permPermissionsDelete", "permPermissionsDeleteDescription"],
};

export function permissionLabel(name: string, t: (key: string) => string): string {
  const keys = permissionI18n[name];
  if (keys) return t(keys[0]);
  const [scope, action] = name.split(":");
  const scopeName = t(`permissionScope_${scope}`);
  const actionName = t(`permissionAction_${action}`);
  return `${scopeName === `permissionScope_${scope}` ? scope.replaceAll("_", " ") : scopeName} · ${actionName === `permissionAction_${action}` ? action : actionName}`;
}

export function permissionDescription(name: string, fallback: string, t: (key: string) => string): string {
  const keys = permissionI18n[name];
  return keys ? t(keys[1]) : fallback;
}

const endpoint = (branch: Branch, path: string) => `/agent/${branch.id}/api/v1${path}`;

async function request<T>(branch: Branch, path: string, init?: RequestInit): Promise<T> {
  const response = await fetch(endpoint(branch, path), {
    ...init,
    headers: { "content-type": "application/json", ...init?.headers },
  });
  if (!response.ok) {
    const message = await response.text().catch(() => "");
    throw new Error(message || `Request failed (${response.status})`);
  }
  if (response.status === 204) return undefined as T;
  return response.json() as Promise<T>;
}

export const accessControlApi = {
  users: (branch: Branch) => request<AdminUser[]>(branch, "/admin/users"),
  createUser: (branch: Branch, body: { email: string; name: string; password: string; roles: string[] }) =>
    request<AdminUser>(branch, "/admin/users", { method: "POST", body: JSON.stringify(body) }),
  updateUser: (branch: Branch, id: number, body: { email: string; name: string; password?: string; roles: string[] }) =>
    request<AdminUser>(branch, `/admin/users/${id}`, { method: "PUT", body: JSON.stringify(body) }),
  deleteUser: (branch: Branch, id: number) =>
    request<void>(branch, `/admin/users/${id}`, { method: "DELETE" }),
  roles: (branch: Branch) => request<AdminRole[]>(branch, "/admin/roles"),
  saveRole: (branch: Branch, body: { name: string; permissions: string[] }, id?: number) =>
    request<AdminRole>(branch, id ? `/admin/roles/${id}` : "/admin/roles", {
      method: id ? "PUT" : "POST", body: JSON.stringify(body),
    }),
  deleteRole: (branch: Branch, id: number) =>
    request<void>(branch, `/admin/roles/${id}`, { method: "DELETE" }),
  permissions: (branch: Branch) => request<AdminPermission[]>(branch, "/admin/permissions"),
  savePermission: (branch: Branch, body: { name: string; description: string }, id?: number) =>
    request<AdminPermission>(branch, id ? `/admin/permissions/${id}` : "/admin/permissions", {
      method: id ? "PUT" : "POST", body: JSON.stringify(body),
    }),
  deletePermission: (branch: Branch, id: number) =>
    request<void>(branch, `/admin/permissions/${id}`, { method: "DELETE" }),
};

export const globalIdentityApi = {
  branches: async () => {
    const response = await fetch("/central/api/v1/branches/status", { cache: "no-store" });
    if (!response.ok) throw new Error("Branch operational status is unavailable.");
    return response.json() as Promise<BranchRuntimeStatus[]>;
  },
  list: (branch: Branch) => request<GlobalIdentity[]>(branch, "/admin/identities"),
  audit: (branch: Branch) => request<IdentityAuditEvent[]>(branch, "/admin/audit-events"),
  create: (branch: Branch, body: { email: string; name: string; password: string; memberships: GlobalIdentityMembership[] }) =>
    request<GlobalIdentity>(branch, "/admin/identities", { method: "POST", body: JSON.stringify(body) }),
  update: (branch: Branch, body: { id: number; email: string; name: string; password?: string; memberships: GlobalIdentityMembership[] }) =>
    request<GlobalIdentity>(branch, "/admin/identities", { method: "PUT", body: JSON.stringify(body) }),
  delete: (branch: Branch, id: number) =>
    request<void>(branch, "/admin/identities", { method: "DELETE", body: JSON.stringify({ id }) }),
};
