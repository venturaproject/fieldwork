import { useLanguage } from "@/i18n/language";

const BrandMark = ({
  className = "",
  isCollapsed = false,
}: {
  className?: string;
  isCollapsed?: boolean;
}) => {
  const { t } = useLanguage();
  return (
    <img
      src="/fieldwork.svg"
      alt={t("appName")}
      className={`${className || (isCollapsed ? "size-9" : "size-9")} rounded-lg`}
    />
  );
};

export default BrandMark;
