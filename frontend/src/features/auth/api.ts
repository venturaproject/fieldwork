import type { Branch } from "@/domain/branch";

export type Session = {
  user: {
    id: number;
    email: string;
    name: string;
    avatar: string | null;
    preferences: {
      theme: "light" | "dark" | "system";
      font: "inter" | "manrope" | "system";
      density: "comfortable" | "compact";
      items: string[];
    };
    branch_id: string;
    roles: string[];
  };
  permissions: string[];
  roles: string[];
};

const authorizedBranchesStorageKey = "fieldwork.authorizedBranches";

export function rememberAuthorizedBranches(branches: Branch[]) {
  window.localStorage.setItem(authorizedBranchesStorageKey, JSON.stringify(branches));
}

export function getAuthorizedBranches(): Branch[] {
  try {
    const stored = window.localStorage.getItem(authorizedBranchesStorageKey);
    if (!stored) return [];
    const value: unknown = JSON.parse(stored);
    if (!Array.isArray(value)) return [];
    return value.filter((item): item is Branch =>
      typeof item === "object"
      && item !== null
      && typeof item.id === "string"
      && typeof item.name === "string"
      && typeof item.city === "string"
      && typeof item.code === "string"
      && item.enabled === true
      && item.provisioned === true,
    );
  } catch {
    return [];
  }
}

export function clearAuthorizedBranches() {
  window.localStorage.removeItem(authorizedBranchesStorageKey);
}

const endpoint = (branch: Branch, path: string) => `/agent/${branch.id}/api/v1/auth${path}`;

async function readSessionResponse(response: Response): Promise<Session> {
  if (!response.ok) {
    if (response.status === 401) throw new Error("No hay una sesión activa");
    throw new Error("No se pudo completar la solicitud de sesión");
  }
  return response.json() as Promise<Session>;
}

export async function login(branch: Branch, loginName: string, password: string): Promise<Session> {
  return readSessionResponse(await fetch(endpoint(branch, "/login"), {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ login: loginName, password }),
  }));
}

export async function loginAcrossBranches(
  branches: Branch[],
  loginName: string,
  password: string,
): Promise<Array<{ branch: Branch; session: Session }>> {
  let permittedBranches = branches;
  try {
    const response = await fetch("/central/api/v1/auth/login", {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ email: loginName, password }),
    });
    if (response.status === 401 || response.status === 403) {
      throw new Error("Invalid email or password");
    }
    if (!response.ok) throw new Error(`Central identity is unavailable (${response.status})`);
    const identity = await response.json() as { branches: Branch[] };
    permittedBranches = branches.filter((branch) =>
      identity.branches.some((permitted) => permitted.id === branch.id),
    );
    if (permittedBranches.length === 0) {
      throw new Error("This account has no enabled branch access");
    }
  } catch (error) {
    if (error instanceof Error && (
      error.message === "Invalid email or password"
      || error.message === "This account has no enabled branch access"
    )) {
      throw error;
    }
    // Agents keep a protected local credential cache so sign-in can continue
    // when the central identity service is unreachable.
  }

  const sessions = await Promise.allSettled(
    permittedBranches.map(async (branch) => ({
      branch,
      session: await login(branch, loginName, password),
    })),
  );
  const available = sessions.flatMap((result) =>
    result.status === "fulfilled" ? [result.value] : [],
  );
  if (available.length === 0) throw new Error("No available branch could authenticate this account");
  return available;
}

export async function getSession(branch: Branch): Promise<Session> {
  return readSessionResponse(await fetch(endpoint(branch, "/me")));
}


export async function logout(branch: Branch): Promise<void> {
  const response = await fetch(endpoint(branch, "/logout"), { method: "POST" });
  if (!response.ok) throw new Error("No se pudo cerrar la sesión");
}
