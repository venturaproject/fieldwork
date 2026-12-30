export type BranchRuntimeStatus = {
  id: string;
  name: string;
  city: string;
  code: string;
  enabled: boolean;
  provisioned: boolean;
  online: boolean;
  last_seen_at: string | null;
  last_sync_at: string | null;
  identity_cache_synced_at: string | null;
  pending_count: number;
  rejected_count: number;
  roles: string[];
};
