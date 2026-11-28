/// <reference types="vite/client" />

interface ImportMetaEnv {
  /** The server's origin for a build hosted elsewhere (see lib/server.ts); unset for same-site. */
  readonly VITE_SERVER_ORIGIN?: string;
}

interface ImportMeta {
  readonly env: ImportMetaEnv;
}
