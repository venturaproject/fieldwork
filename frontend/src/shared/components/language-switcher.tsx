import { Check } from 'lucide-react'
import { Button } from '@/shared/ui/button'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from '@/shared/ui/dropdown-menu'
import { useLanguage } from '@/i18n/language'

export function LanguageSwitcher() {
  const { language, toggleLanguage, t } = useLanguage()
  const languageOptions: { value: "es" | "en"; label: string }[] = [
    { value: "es", label: t("spanishLanguage") },
    { value: "en", label: t("englishLanguage") },
  ]
  const current = languageOptions.find((option) => option.value === language) ?? languageOptions[0]

  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button variant="ghost" size="sm" className="h-8 px-2.5" aria-label={t("changeLanguage")}>
          <span>{current.value.toUpperCase()}</span>
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" className="min-w-36">
        {languageOptions.map((option) => (
          <DropdownMenuItem
            key={option.value}
            onSelect={() => {
              if (option.value !== language) toggleLanguage()
            }}
            className="gap-2"
          >
            <span className="flex-1">{option.label}</span>
            {option.value === language && <Check className="size-4 text-primary" />}
          </DropdownMenuItem>
        ))}
      </DropdownMenuContent>
    </DropdownMenu>
  )
}
