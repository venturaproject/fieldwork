/// <reference types="vite/client" />

interface ImportMetaEnv {
  readonly VITE_FIELDWORK_FAULTS_ENABLED?: string;
}

interface ImportMeta {
  readonly env: ImportMetaEnv;
}
