import { invoke as tauriInvoke } from '@tauri-apps/api/core';
import { listen as tauriListen } from '@tauri-apps/api/event';

/**
 * آیا برنامه داخل WebView دسکتاپ Tauri اجرا می‌شود؟
 * در حالت مرورگر (نسخه وب) false است و همه‌چیز به مسیر قبلی برمی‌گردد.
 */
export function isDesktop(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

export async function invokeCommand<T>(
  command: string,
  args?: Record<string, unknown>
): Promise<T> {
  if (!isDesktop()) {
    throw new Error('NOT_DESKTOP');
  }
  return tauriInvoke<T>(command, args);
}

export async function listenDesktopEvent<T>(
  event: string,
  handler: (payload: T) => void
): Promise<() => void> {
  if (!isDesktop()) {
    return () => undefined;
  }
  const unlisten = await tauriListen<T>(event, (received) => {
    handler(received.payload);
  });
  return unlisten;
}

/** پیام خطای Rust (String) را به متن نمایش‌دادنی تبدیل می‌کند. */
export function toDisplayError(error: unknown, fallback: string): string {
  const raw =
    typeof error === 'string'
      ? error
      : error instanceof Error
      ? error.message
      : '';

  if (!raw) return fallback;
  if (raw.includes('TMDB_API_KEY_MISSING')) {
    return 'کلید TMDB API تنظیم نشده است. آن را در تنظیمات برنامه یا متغیر محیطی TMDB_API_KEY قرار دهید.';
  }
  if (raw === 'NOT_DESKTOP') {
    return 'این قابلیت فقط در نسخه دسکتاپ در دسترس است.';
  }
  return raw.replace(/^[A-Z_]+:\s*/, '') || fallback;
}
