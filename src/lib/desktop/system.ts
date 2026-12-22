import { invokeCommand, isDesktop, toDisplayError } from './tauri';

/** استارت‌آپ و سینی سیستم فقط در نسخه دسکتاپ Tauri معنا دارند. */
export function isBackgroundModeSupported(): boolean {
  return isDesktop();
}

export async function getAutostartEnabled(): Promise<boolean> {
  if (!isDesktop()) return false;
  try {
    return await invokeCommand<boolean>('get_autostart_enabled');
  } catch (error) {
    throw new Error(toDisplayError(error, 'خواندن وضعیت اجرای خودکار ناموفق بود.'));
  }
}

export async function setAutostartEnabled(enabled: boolean): Promise<boolean> {
  if (!isDesktop()) {
    throw new Error('تنظیم اجرای خودکار فقط در نسخه دسکتاپ در دسترس است.');
  }
  try {
    return await invokeCommand<boolean>('set_autostart_enabled', { enabled });
  } catch (error) {
    throw new Error(toDisplayError(error, 'تغییر وضعیت اجرای خودکار ناموفق بود.'));
  }
}
