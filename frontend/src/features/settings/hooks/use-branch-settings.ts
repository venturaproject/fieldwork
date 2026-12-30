import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import type { Branch } from "@/domain/branch";
import {
  deleteBranchSetting,
  listBranchSettings,
  saveBranchSettings,
} from "@/features/settings/api/branches";

const branchSettingsKey = (branchId: string) => ["branches", "settings", branchId] as const;

export function useBranchSettings(branch: Branch) {
  const queryClient = useQueryClient();
  const query = useQuery({
    queryKey: branchSettingsKey(branch.id),
    queryFn: () => listBranchSettings(branch),
  });
  const mutation = useMutation({
    mutationFn: (settings: Branch[]) => saveBranchSettings(branch, settings),
    onSuccess: async (settings) => {
      queryClient.setQueryData(branchSettingsKey(branch.id), settings);
      await queryClient.invalidateQueries({ queryKey: ["branches", "enabled"] });
    },
  });
  const deleteMutation = useMutation({
    mutationFn: (id: string) => deleteBranchSetting(branch, id),
    onSuccess: async () => {
      await queryClient.invalidateQueries({ queryKey: branchSettingsKey(branch.id) });
      await queryClient.invalidateQueries({ queryKey: ["branches"] });
    },
  });

  return { query, mutation, deleteMutation };
}
