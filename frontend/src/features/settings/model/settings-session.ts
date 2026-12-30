export type SettingsSession = {
  user: {
    name: string;
    email: string;
    avatar: string | null;
    preferences: {
      theme: "light" | "dark" | "system";
      font: "inter" | "manrope" | "system";
      density: "comfortable" | "compact";
      items: string[];
    };
  };
  roles: string[];
};
