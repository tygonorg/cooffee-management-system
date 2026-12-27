import { useState, useEffect, useCallback, type FormEvent } from 'react';
import { useNavigate, useSearchParams, useLocation } from 'react-router-dom';
import {
  Coffee,
  KeyRound,
  User as UserIcon,
  Lock,
  Eye,
  EyeOff,
  Delete,
  Loader2,
  ShieldCheck,
  QrCode,
  Printer,
  AlertCircle,
} from 'lucide-react';
import { useAuth } from '../contexts/AuthContext';

type LoginTab = 'password' | 'pin';

const DEMO_ACCOUNTS = [
  { role: 'Chủ quán', username: 'admin', password: 'admin123', pin: '1111' },
  { role: 'Quản lý ca', username: 'manager', password: 'manager123', pin: '2222' },
  { role: 'Thu ngân', username: 'cashier', password: 'cashier123', pin: '3333' },
  { role: 'Pha chế', username: 'barista', password: 'barista123', pin: '4444' },
];

export function LoginPage() {
  const { user, login, pinLogin, sessionMessage, clearSessionMessage } = useAuth();
  const navigate = useNavigate();
  const location = useLocation();
  const [searchParams] = useSearchParams();

  const initialTab: LoginTab = searchParams.get('mode') === 'pin' ? 'pin' : 'password';
  const [tab, setTab] = useState<LoginTab>(initialTab);

  // Password form state
  const [username, setUsername] = useState('');
  const [password, setPassword] = useState('');
  const [showPassword, setShowPassword] = useState(false);

  // PIN pad state
  const [pin, setPin] = useState('');

  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const from = (location.state as { from?: string } | null)?.from || '/';

  useEffect(() => {
    if (user) {
      navigate(from, { replace: true });
    }
  }, [user, from, navigate]);

  useEffect(() => {
    if (searchParams.get('mode') === 'pin') {
      setTab('pin');
    }
  }, [searchParams]);

  const handlePasswordSubmit = async (e: FormEvent) => {
    e.preventDefault();
    setError(null);
    clearSessionMessage();

    if (!username.trim() || !password) {
      setError('Vui lòng nhập tên đăng nhập và mật khẩu.');
      return;
    }

    setSubmitting(true);
    try {
      await login(username.trim(), password);
      navigate(from, { replace: true });
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Đăng nhập thất bại.');
    } finally {
      setSubmitting(false);
    }
  };

  const submitPin = useCallback(
    async (value: string) => {
      if (value.length < 4 || value.length > 6) {
        setError('Mã PIN phải gồm 4 đến 6 chữ số.');
        return;
      }
      setError(null);
      clearSessionMessage();
      setSubmitting(true);
      try {
        await pinLogin(value);
        navigate(from, { replace: true });
      } catch (err) {
        setError(err instanceof Error ? err.message : 'Mã PIN không đúng.');
        setPin('');
      } finally {
        setSubmitting(false);
      }
    },
    [pinLogin, clearSessionMessage, from, navigate],
  );

  const handleDigit = useCallback(
    (digit: string) => {
      if (submitting) return;
      setError(null);
      setPin((prev) => (prev.length < 6 ? prev + digit : prev));
    },
    [submitting],
  );

  const handleBackspace = useCallback(() => {
    if (submitting) return;
    setError(null);
    setPin((prev) => prev.slice(0, -1));
  }, [submitting]);

  const handleClearPin = useCallback(() => {
    if (submitting) return;
    setError(null);
    setPin('');
  }, [submitting]);

  // Support physical keyboard when PIN tab is active
  useEffect(() => {
    if (tab !== 'pin') return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement) {
        return;
      }
      if (/^[0-9]$/.test(e.key)) {
        handleDigit(e.key);
      } else if (e.key === 'Backspace') {
        handleBackspace();
      } else if (e.key === 'Escape') {
        handleClearPin();
      } else if (e.key === 'Enter' && pin.length >= 4) {
        void submitPin(pin);
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [tab, pin, handleDigit, handleBackspace, handleClearPin, submitPin]);

  const quickFillAccount = (acc: (typeof DEMO_ACCOUNTS)[number]) => {
    setError(null);
    if (tab === 'password') {
      setUsername(acc.username);
      setPassword(acc.password);
    } else {
      setPin(acc.pin);
    }
  };

  return (
    <div className="grid min-h-screen bg-cream-50 lg:grid-cols-12">
      {/* Left Hero Panel (Desktop) */}
      <div className="relative hidden flex-col justify-between overflow-hidden bg-espresso-900 p-10 text-cream-50 lg:col-span-5 lg:flex xl:p-14">
        <div className="pointer-events-none absolute -top-24 -right-24 h-80 w-80 rounded-full bg-roast-500/15 blur-3xl" />
        <div className="pointer-events-none absolute -bottom-24 -left-24 h-80 w-80 rounded-full bg-roast-600/20 blur-3xl" />

        <div className="relative flex items-center gap-3">
          <div className="flex h-12 w-12 items-center justify-center rounded-2xl bg-gradient-to-br from-roast-400 to-roast-600 text-espresso-950 shadow-lg shadow-black/30">
            <Coffee className="h-6 w-6" />
          </div>
          <div>
            <p className="text-lg font-bold tracking-tight">Cà Phê Mộc</p>
            <p className="text-xs text-espresso-300">Cafe Management System · v0.1</p>
          </div>
        </div>

        <div className="relative space-y-6">
          <span className="inline-flex items-center gap-1.5 rounded-full bg-roast-500/15 px-3 py-1 text-xs font-semibold text-roast-300 ring-1 ring-roast-400/30">
            Phase 0 · Nền tảng &amp; Phân quyền
          </span>
          <h1 className="text-3xl leading-tight font-bold text-cream-50 xl:text-4xl">
            Vận hành quán cà phê gọn gàng, minh bạch từng đồng tiền mặt.
          </h1>
          <p className="max-w-md text-sm leading-relaxed text-espresso-200">
            Kiến trúc chuẩn Rust (Axum + SQLx dual-driver SQLite/PostgreSQL) &amp;
            React Tailwind CSS, sẵn sàng mở rộng POS, VietQR động, lưu vết két
            tiền, KDS pha chế, kho WAC/BOM và báo cáo P&amp;L.
          </p>

          <div className="grid grid-cols-1 gap-3 pt-2">
            <div className="flex items-start gap-3 rounded-2xl bg-espresso-800/60 p-3.5 ring-1 ring-espresso-700/60">
              <ShieldCheck className="mt-0.5 h-5 w-5 shrink-0 text-roast-400" />
              <div>
                <p className="text-xs font-semibold text-cream-50">
                  Phân quyền RBAC &amp; PIN đổi ca nhanh
                </p>
                <p className="mt-0.5 text-xs text-espresso-300">
                  Mã hóa Argon2, JWT tự khóa ngay khi tài khoản ngừng hoạt động.
                </p>
              </div>
            </div>
            <div className="flex items-start gap-3 rounded-2xl bg-espresso-800/60 p-3.5 ring-1 ring-espresso-700/60">
              <QrCode className="mt-0.5 h-5 w-5 shrink-0 text-roast-400" />
              <div>
                <p className="text-xs font-semibold text-cream-50">
                  Sẵn sàng VietQR động &amp; Lưu vết Cash Ledger
                </p>
                <p className="mt-0.5 text-xs text-espresso-300">
                  Cấu hình sẵn ngân hàng, VAT và tiền tệ VNĐ kiểu số nguyên chính xác.
                </p>
              </div>
            </div>
            <div className="flex items-start gap-3 rounded-2xl bg-espresso-800/60 p-3.5 ring-1 ring-espresso-700/60">
              <Printer className="mt-0.5 h-5 w-5 shrink-0 text-roast-400" />
              <div>
                <p className="text-xs font-semibold text-cream-50">
                  Hóa đơn nhiệt chuẩn 80mm / 58mm
                </p>
                <p className="mt-0.5 text-xs text-espresso-300">
                  Tùy biến thông tin quán và lời cảm ơn chân hóa đơn ngay trong Cài đặt.
                </p>
              </div>
            </div>
          </div>
        </div>

        <p className="relative text-xs text-espresso-400">
          Múi giờ: Asia/Ho_Chi_Minh · Tiền tệ: VNĐ (₫) · Ngôn ngữ: Tiếng Việt
        </p>
      </div>

      {/* Right Auth Card */}
      <div className="flex flex-col items-center justify-center p-5 sm:p-10 lg:col-span-7">
        <div className="w-full max-w-md">
          {/* Mobile Brand */}
          <div className="mb-6 flex items-center justify-center gap-3 lg:hidden">
            <div className="flex h-11 w-11 items-center justify-center rounded-2xl bg-espresso-900 text-roast-400">
              <Coffee className="h-6 w-6" />
            </div>
            <div>
              <p className="text-lg font-bold text-espresso-950">Cà Phê Mộc</p>
              <p className="text-xs text-espresso-500">Cafe Management System</p>
            </div>
          </div>

          <div className="rounded-3xl border border-cream-200 bg-white p-6 shadow-xl shadow-espresso-950/5 sm:p-8">
            <div className="mb-6">
              <h2 className="text-2xl font-bold text-espresso-950">Đăng nhập</h2>
              <p className="mt-1 text-sm text-espresso-500">
                Chọn đăng nhập bằng tài khoản hoặc mã PIN nhanh cho máy POS dùng chung.
              </p>
            </div>

            {/* Tabs */}
            <div className="mb-6 grid grid-cols-2 gap-1.5 rounded-2xl bg-cream-100 p-1.5">
              <button
                type="button"
                onClick={() => {
                  setTab('password');
                  setError(null);
                }}
                className={`flex items-center justify-center gap-2 rounded-xl px-3 py-2.5 text-sm font-semibold transition ${
                  tab === 'password'
                    ? 'bg-white text-espresso-950 shadow-sm'
                    : 'text-espresso-600 hover:text-espresso-900'
                }`}
              >
                <UserIcon className="h-4 w-4" />
                Tài khoản
              </button>
              <button
                type="button"
                onClick={() => {
                  setTab('pin');
                  setError(null);
                }}
                className={`flex items-center justify-center gap-2 rounded-xl px-3 py-2.5 text-sm font-semibold transition ${
                  tab === 'pin'
                    ? 'bg-white text-espresso-950 shadow-sm'
                    : 'text-espresso-600 hover:text-espresso-900'
                }`}
              >
                <KeyRound className="h-4 w-4" />
                Mã PIN nhanh
              </button>
            </div>

            {(error || sessionMessage) && (
              <div className="mb-5 flex items-start gap-2.5 rounded-xl border border-rose-200 bg-rose-50 px-3.5 py-3 text-sm text-rose-800">
                <AlertCircle className="mt-0.5 h-4 w-4 shrink-0 text-rose-600" />
                <span>{error ?? sessionMessage}</span>
              </div>
            )}

            {tab === 'password' ? (
              <form onSubmit={(e) => void handlePasswordSubmit(e)} className="space-y-4">
                <div>
                  <label className="mb-1.5 block text-xs font-semibold text-espresso-700">
                    Tên đăng nhập
                  </label>
                  <div className="relative">
                    <UserIcon className="pointer-events-none absolute top-1/2 left-3.5 h-4 w-4 -translate-y-1/2 text-espresso-400" />
                    <input
                      type="text"
                      value={username}
                      onChange={(e) => setUsername(e.target.value)}
                      autoComplete="username"
                      placeholder="VD: admin"
                      className="w-full rounded-xl border border-cream-300 bg-cream-50/50 py-2.5 pr-4 pl-10 text-sm text-espresso-950 outline-none transition placeholder:text-espresso-400 focus:border-roast-500 focus:bg-white focus:ring-2 focus:ring-roast-500/20"
                    />
                  </div>
                </div>

                <div>
                  <label className="mb-1.5 block text-xs font-semibold text-espresso-700">
                    Mật khẩu
                  </label>
                  <div className="relative">
                    <Lock className="pointer-events-none absolute top-1/2 left-3.5 h-4 w-4 -translate-y-1/2 text-espresso-400" />
                    <input
                      type={showPassword ? 'text' : 'password'}
                      value={password}
                      onChange={(e) => setPassword(e.target.value)}
                      autoComplete="current-password"
                      placeholder="Nhập mật khẩu"
                      className="w-full rounded-xl border border-cream-300 bg-cream-50/50 py-2.5 pr-11 pl-10 text-sm text-espresso-950 outline-none transition placeholder:text-espresso-400 focus:border-roast-500 focus:bg-white focus:ring-2 focus:ring-roast-500/20"
                    />
                    <button
                      type="button"
                      onClick={() => setShowPassword((v) => !v)}
                      className="absolute top-1/2 right-3 -translate-y-1/2 rounded-lg p-1 text-espresso-400 hover:bg-cream-100 hover:text-espresso-700"
                      aria-label={showPassword ? 'Ẩn mật khẩu' : 'Hiện mật khẩu'}
                    >
                      {showPassword ? (
                        <EyeOff className="h-4 w-4" />
                      ) : (
                        <Eye className="h-4 w-4" />
                      )}
                    </button>
                  </div>
                </div>

                <button
                  type="submit"
                  disabled={submitting}
                  className="mt-2 flex w-full items-center justify-center gap-2 rounded-xl bg-espresso-900 py-3 text-sm font-semibold text-cream-50 shadow-md shadow-espresso-950/15 transition hover:bg-espresso-800 disabled:opacity-60"
                >
                  {submitting && <Loader2 className="h-4 w-4 animate-spin" />}
                  {submitting ? 'Đang đăng nhập…' : 'Đăng nhập hệ thống'}
                </button>
              </form>
            ) : (
              <div className="space-y-5">
                {/* PIN Dots */}
                <div className="flex flex-col items-center gap-2 rounded-2xl border border-cream-200 bg-cream-50 py-4">
                  <span className="text-xs font-medium text-espresso-500">
                    Nhập mã PIN nhân viên (4–6 số)
                  </span>
                  <div className="flex items-center gap-3 py-1">
                    {Array.from({ length: 6 }).map((_, idx) => {
                      const filled = idx < pin.length;
                      return (
                        <span
                          key={idx}
                          className={`h-4 w-4 rounded-full transition-all ${
                            filled
                              ? 'scale-110 bg-roast-600 shadow-sm shadow-roast-600/40'
                              : idx < 4
                                ? 'border-2 border-espresso-300 bg-white'
                                : 'border border-dashed border-cream-300 bg-white/70'
                          }`}
                        />
                      );
                    })}
                  </div>
                </div>

                {/* Touch Keypad */}
                <div className="grid grid-cols-3 gap-2.5">
                  {['1', '2', '3', '4', '5', '6', '7', '8', '9'].map((digit) => (
                    <button
                      key={digit}
                      type="button"
                      disabled={submitting}
                      onClick={() => handleDigit(digit)}
                      className="flex h-14 items-center justify-center rounded-2xl border border-cream-200 bg-cream-50/70 text-xl font-bold text-espresso-900 tabular-nums transition hover:border-roast-300 hover:bg-roast-50 active:scale-95 disabled:opacity-50"
                    >
                      {digit}
                    </button>
                  ))}
                  <button
                    type="button"
                    disabled={submitting}
                    onClick={handleClearPin}
                    className="flex h-14 items-center justify-center rounded-2xl border border-cream-200 bg-white text-sm font-semibold text-espresso-500 transition hover:bg-cream-100 active:scale-95"
                  >
                    Xóa
                  </button>
                  <button
                    type="button"
                    disabled={submitting}
                    onClick={() => handleDigit('0')}
                    className="flex h-14 items-center justify-center rounded-2xl border border-cream-200 bg-cream-50/70 text-xl font-bold text-espresso-900 tabular-nums transition hover:border-roast-300 hover:bg-roast-50 active:scale-95"
                  >
                    0
                  </button>
                  <button
                    type="button"
                    disabled={submitting}
                    onClick={handleBackspace}
                    aria-label="Xóa 1 số"
                    className="flex h-14 items-center justify-center rounded-2xl border border-cream-200 bg-white text-espresso-700 transition hover:bg-cream-100 active:scale-95"
                  >
                    <Delete className="h-5 w-5" />
                  </button>
                </div>

                <button
                  type="button"
                  disabled={submitting || pin.length < 4}
                  onClick={() => void submitPin(pin)}
                  className="flex w-full items-center justify-center gap-2 rounded-xl bg-roast-600 py-3 text-sm font-semibold text-white shadow-md shadow-roast-700/20 transition hover:bg-roast-700 disabled:opacity-50"
                >
                  {submitting && <Loader2 className="h-4 w-4 animate-spin" />}
                  {submitting ? 'Đang xác thực…' : 'Vào ca làm việc'}
                </button>
              </div>
            )}
          </div>

          {/* Dev-only Demo Account Hints */}
          {import.meta.env.DEV && (
            <div className="mt-5 rounded-2xl border border-roast-200 bg-roast-50/70 p-4">
              <p className="mb-2.5 text-xs font-semibold text-roast-800">
                Tài khoản demo (môi trường dev — bấm để điền nhanh):
              </p>
              <div className="grid grid-cols-2 gap-2">
                {DEMO_ACCOUNTS.map((acc) => (
                  <button
                    key={acc.username}
                    type="button"
                    onClick={() => quickFillAccount(acc)}
                    className="rounded-xl border border-roast-200 bg-white px-3 py-2 text-left transition hover:border-roast-400 hover:bg-roast-50"
                  >
                    <p className="text-xs font-bold text-espresso-900">{acc.role}</p>
                    <p className="mt-0.5 text-[11px] text-espresso-600 tabular-nums">
                      {tab === 'password'
                        ? `${acc.username} / ${acc.password}`
                        : `PIN: ${acc.pin}`}
                    </p>
                  </button>
                ))}
              </div>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
