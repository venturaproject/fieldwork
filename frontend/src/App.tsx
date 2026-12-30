import { BrowserRouter } from "react-router-dom";
import { AppRoutes } from "./app/routes";
import { LanguageProvider } from "./i18n/language";
import { ThemeProvider } from "./shared/context/theme-context";
import { Toaster } from "@/shared/ui/sonner";

export default function App() {
  return (
    <BrowserRouter>
      <ThemeProvider storageKey="fieldwork-theme">
        <LanguageProvider><AppRoutes /></LanguageProvider>
        <Toaster position="top-right" />
      </ThemeProvider>
    </BrowserRouter>
  );
}
