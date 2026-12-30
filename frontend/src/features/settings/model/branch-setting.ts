import type { Branch } from "@/domain/branch";

export type BranchSetting = Branch;
export type BranchSettingUpdate = Pick<Branch, "id" | "name" | "city" | "code" | "enabled" | "sort_order">;
