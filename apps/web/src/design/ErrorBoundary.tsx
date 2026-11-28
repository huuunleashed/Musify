import { Component, type ErrorInfo, type ReactNode } from 'react';

interface Props {
  children: ReactNode;
  /** What the failed area was, for the message: "trang này", "trình phát". */
  area: string;
  /** Changing this clears the error, e.g. the current path after navigating away. */
  resetKey?: string;
}

interface State {
  error: Error | null;
  resetKey: string | undefined;
}

/**
 * Contains a rendering failure to the part of the app it happened in, so a
 * bug in one view never blanks the whole screen or stops the music.
 */
export class ErrorBoundary extends Component<Props, State> {
  state: State = { error: null, resetKey: this.props.resetKey };

  static getDerivedStateFromError(error: Error): Partial<State> {
    return { error };
  }

  static getDerivedStateFromProps(props: Props, state: State): Partial<State> | null {
    return props.resetKey === state.resetKey ? null : { error: null, resetKey: props.resetKey };
  }

  componentDidCatch(error: Error, info: ErrorInfo): void {
    console.error(`[${this.props.area}]`, error, info.componentStack);
  }

  render() {
    if (!this.state.error) return this.props.children;
    return (
      <div role="alert" className="px-(--gutter) py-24">
        <p className="font-display text-2xl font-bold">Đã có lỗi ở {this.props.area}</p>
        <p className="mt-2 text-ink-2">
          Phần còn lại của ứng dụng vẫn hoạt động. Bạn có thể thử lại hoặc tải lại trang.
        </p>
        <div className="mt-5 flex gap-3">
          <button
            type="button"
            onClick={() => this.setState({ error: null })}
            className="rounded-full bg-ink px-5 py-2.5 font-semibold text-on-ink"
          >
            Thử lại
          </button>
          <button
            type="button"
            onClick={() => window.location.reload()}
            className="rounded-full bg-wash px-5 py-2.5 font-semibold hover:bg-wash-strong"
          >
            Tải lại trang
          </button>
        </div>
      </div>
    );
  }
}
