import { Component, type ReactNode } from 'react';
import { AlertTriangle } from 'lucide-react';

interface WorkspaceErrorBoundaryProps {
  children: ReactNode;
  title: string;
}

interface WorkspaceErrorBoundaryState {
  error: Error | null;
}

/**
 * مرز خطای رندر: اگر داده قدیمی یا ناسازگار باعث خطای یک بخش شود،
 * به‌جای صفحه سیاه، پیام قابل بازیابی نمایش داده می‌شود.
 */
export class WorkspaceErrorBoundary extends Component<
  WorkspaceErrorBoundaryProps,
  WorkspaceErrorBoundaryState
> {
  state: WorkspaceErrorBoundaryState = { error: null };

  static getDerivedStateFromError(error: Error): WorkspaceErrorBoundaryState {
    return { error };
  }

  render() {
    if (this.state.error) {
      return (
        <div className="flex flex-1 flex-col items-center justify-center gap-3 p-10 text-center">
          <AlertTriangle className="h-9 w-9 text-amber-400" />
          <div>
            <p className="text-[14px] font-semibold text-white">
              نمایش «{this.props.title}» با خطا متوقف شد
            </p>
            <p className="mt-1 max-w-md text-[12.5px] leading-relaxed text-white/50">
              داده‌های این بخش قابل خواندن نبودند. سایر بخش‌های برنامه سالم هستند.
            </p>
          </div>
          <button
            type="button"
            onClick={() => this.setState({ error: null })}
            className="rounded-lg bg-[#2997d5] px-4 py-2 text-[12.5px] font-medium text-white hover:bg-[#3aa8e4]"
          >
            تلاش دوباره
          </button>
          <p className="font-latin max-w-lg truncate text-[11px] text-white/35" dir="ltr">
            {this.state.error.message}
          </p>
        </div>
      );
    }
    return this.props.children;
  }
}
