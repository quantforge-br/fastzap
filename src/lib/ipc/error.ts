// `invoke` rejects with the backend's `{ message }`, not an `Error`.
export function errorMessage(e: unknown): string {
  if (typeof e === "string") return e;
  const message = (e as { message?: unknown } | null)?.message;
  return typeof message === "string" ? message : String(e);
}
