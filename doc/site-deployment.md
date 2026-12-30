# Project overview site

The portfolio landing page is maintained in `site/` and deployed with the
GitHub Actions workflow at `.github/workflows/pages.yml`. The workflow
substitutes the repository URL at deploy time and publishes the static site.

To enable deployment in GitHub:

1. Push the repository to GitHub with the workflow on its default branch.
2. Open **Settings → Pages** and set **Build and deployment → Source** to
   **GitHub Actions**.
3. Push a change under `site/` or run **Deploy project page** manually from the
   Actions tab.

The landing page uses the supplied `doc/header.png` and the Playwright dashboard
capture `doc/dashboard-overview.png`, copied into `site/assets/`. If either
source image changes, refresh the corresponding asset copy as well.

The page describes the project as a reference/learning application and calls
out current limitations rather than presenting it as production-ready.
