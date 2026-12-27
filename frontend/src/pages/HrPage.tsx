import { useMemo, useState, type FormEvent } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  AlertCircle,
  CalendarClock,
  CheckCircle2,
  ChevronLeft,
  ChevronRight,
  Clock,
  Download,
  KeyRound,
  LogIn,
  LogOut,
  Pencil,
  Plus,
  Trash2,
  Users,
  X,
} from 'lucide-react';
import { api, ApiError } from '../api/client';
import { useAuth } from '../contexts/AuthContext';
import type { EmploymentType, StaffProfileView, WorkShiftName } from '../types';
import {
  EMPLOYMENT_TYPE_META,
  WORK_SHIFT_META,
  firstDayOfMonthInputValue,
  formatDateTimeVN,
  formatMinutesToHoursText,
  formatVnd,
  isManagementRole,
  roleShortLabel,
  todayDateInputValue,
} from '../utils/format';

type HrTab = 'schedule' | 'attendance';

function getMonday(dateStr: string): Date {
  const [y, m, d] = dateStr.split('-').map(Number);
  const dt = new Date(Date.UTC(y, m - 1, d));
  const day = dt.getUTCDay(); // 0=Sun..6=Sat
  const diff = day === 0 ? -6 : 1 - day;
  dt.setUTCDate(dt.getUTCDate() + diff);
  return dt;
}

function addDays(base: Date, days: number): string {
  const d = new Date(base.getTime() + days * 86_400_000);
  return d.toISOString().slice(0, 10);
}

const WEEKDAY_LABELS = ['T2', 'T3', 'T4', 'T5', 'T6', 'T7', 'CN'];

export function HrPage() {
  const { user } = useAuth();
  const isMgr = user ? isManagementRole(user.role) : false;
  const qc = useQueryClient();

  const [tab, setTab] = useState<HrTab>('schedule');
  const [notice, setNotice] = useState<{ kind: 'ok' | 'err'; text: string } | null>(null);

  // Quick attendance panel
  const [pin, setPin] = useState('');
  const [clockNote, setClockNote] = useState('');

  // Week schedule state
  const [weekStart, setWeekStart] = useState(() => getMonday(todayDateInputValue()));
  const weekDays = useMemo(
    () => Array.from({ length: 7 }, (_, i) => addDays(weekStart, i)),
    [weekStart],
  );
  const [showAddSchedule, setShowAddSchedule] = useState<{
    workDate: string;
    userId: string;
  } | null>(null);

  // Attendance & Payroll range
  const [from, setFrom] = useState(firstDayOfMonthInputValue);
  const [to, setTo] = useState(todayDateInputValue);
  const [editingProfile, setEditingProfile] = useState<StaffProfileView | null>(null);

  const showMsg = (kind: 'ok' | 'err', text: string) => {
    setNotice({ kind, text });
    window.setTimeout(() => {
      setNotice((prev) => (prev?.text === text ? null : prev));
    }, 4500);
  };

  const profilesQuery = useQuery({
    queryKey: ['hr', 'staff-profiles'],
    queryFn: api.listStaffProfiles,
    enabled: isMgr,
  });

  const schedulesQuery = useQuery({
    queryKey: ['hr', 'schedules', weekDays[0], weekDays[6]],
    queryFn: () => api.listSchedules({ from: weekDays[0], to: weekDays[6] }),
  });

  const attendanceQuery = useQuery({
    queryKey: ['hr', 'attendance', from, to],
    queryFn: () => api.listAttendance({ from, to }),
    enabled: tab === 'attendance',
  });

  const payrollQuery = useQuery({
    queryKey: ['hr', 'payroll-summary', from, to],
    queryFn: () => api.getPayrollSummary({ from, to }),
    enabled: isMgr && tab === 'attendance',
  });

  const invalidateHr = () => {
    qc.invalidateQueries({ queryKey: ['hr'] });
  };

  const clockInMut = useMutation({
    mutationFn: (usePin: boolean) =>
      api.clockIn({
        pin: usePin ? pin.trim() : undefined,
        note: clockNote.trim(),
      }),
    onSuccess: (row) => {
      setPin('');
      setClockNote('');
      invalidateHr();
      showMsg(
        'ok',
        `${row.user_full_name} đã chấm công VÀO CA lúc ${formatDateTimeVN(row.clock_in_at).slice(11)} (${
          row.clock_in_method === 'pin' ? 'mã PIN' : 'tài khoản'
        }).`,
      );
    },
    onError: (e) => showMsg('err', e instanceof ApiError ? e.message : 'Chấm công vào thất bại.'),
  });

  const clockOutMut = useMutation({
    mutationFn: (usePin: boolean) =>
      api.clockOut({
        pin: usePin ? pin.trim() : undefined,
        note: clockNote.trim(),
      }),
    onSuccess: (row) => {
      setPin('');
      setClockNote('');
      invalidateHr();
      showMsg(
        'ok',
        `${row.user_full_name} đã chấm công RA CA — tổng ${formatMinutesToHoursText(row.worked_minutes)}.`,
      );
    },
    onError: (e) => showMsg('err', e instanceof ApiError ? e.message : 'Chấm công ra thất bại.'),
  });

  const deleteSchedMut = useMutation({
    mutationFn: (id: string) => api.deleteSchedule(id),
    onSuccess: () => {
      invalidateHr();
      showMsg('ok', 'Đã xóa ca phân công.');
    },
    onError: (e) => showMsg('err', e instanceof ApiError ? e.message : 'Xóa ca thất bại.'),
  });

  // Group schedule rows by staff
  const staffRows = useMemo(() => {
    const map = new Map<string, { user_id: string; full_name: string; role: string }>();
    if (isMgr && profilesQuery.data) {
      for (const p of profilesQuery.data) {
        if (p.is_active) {
          map.set(p.user_id, { user_id: p.user_id, full_name: p.full_name, role: p.role });
        }
      }
    }
    for (const s of schedulesQuery.data ?? []) {
      if (!map.has(s.user_id)) {
        map.set(s.user_id, { user_id: s.user_id, full_name: s.user_full_name, role: s.user_role });
      }
    }
    if (map.size === 0 && user) {
      map.set(user.id, { user_id: user.id, full_name: user.full_name, role: user.role });
    }
    return Array.from(map.values());
  }, [isMgr, profilesQuery.data, schedulesQuery.data, user]);

  const handleExportPayroll = async () => {
    try {
      await api.downloadReportCsv('payroll', from, to);
      showMsg('ok', 'Đã xuất bảng công / lương CSV.');
    } catch (e) {
      showMsg('err', e instanceof ApiError ? e.message : 'Xuất CSV thất bại.');
    }
  };

  return (
    <div className="space-y-5">
      {notice && (
        <div
          className={`flex items-center gap-2.5 rounded-xl border px-4 py-3 text-sm font-medium ${
            notice.kind === 'ok'
              ? 'border-emerald-200 bg-emerald-50 text-emerald-800'
              : 'border-rose-200 bg-rose-50 text-rose-800'
          }`}
        >
          {notice.kind === 'ok' ? (
            <CheckCircle2 className="h-4 w-4 shrink-0" />
          ) : (
            <AlertCircle className="h-4 w-4 shrink-0" />
          )}
          <span className="flex-1">{notice.text}</span>
          <button type="button" onClick={() => setNotice(null)} className="rounded-lg p-1 opacity-70 hover:opacity-100">
            <X className="h-4 w-4" />
          </button>
        </div>
      )}

      {/* Quick Clock-In / Clock-Out Station */}
      <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
        {/* 1-click for logged-in user */}
        <div className="rounded-2xl border border-cream-200 bg-white p-5 shadow-xs">
          <div className="flex items-center gap-2.5">
            <div className="flex h-10 w-10 items-center justify-center rounded-xl bg-emerald-100 text-emerald-800">
              <Clock className="h-5 w-5" />
            </div>
            <div>
              <h3 className="text-sm font-bold text-espresso-950">Chấm công cá nhân (1 chạm)</h3>
              <p className="text-xs text-espresso-500">
                Đang đăng nhập: <strong>{user?.full_name}</strong>
              </p>
            </div>
          </div>
          <input
            value={clockNote}
            onChange={(e) => setClockNote(e.target.value)}
            placeholder="Ghi chú ca (tùy chọn)…"
            className="mt-3 w-full rounded-xl border border-cream-300 bg-cream-50 px-3 py-2 text-sm outline-none focus:border-roast-500"
          />
          <div className="mt-3 grid grid-cols-2 gap-2.5">
            <button
              type="button"
              disabled={clockInMut.isPending}
              onClick={() => clockInMut.mutate(false)}
              className="inline-flex items-center justify-center gap-2 rounded-xl bg-emerald-600 px-4 py-2.5 text-sm font-semibold text-white transition hover:bg-emerald-700 disabled:opacity-60"
            >
              <LogIn className="h-4 w-4" />
              Vào ca
            </button>
            <button
              type="button"
              disabled={clockOutMut.isPending}
              onClick={() => clockOutMut.mutate(false)}
              className="inline-flex items-center justify-center gap-2 rounded-xl bg-espresso-900 px-4 py-2.5 text-sm font-semibold text-cream-50 transition hover:bg-espresso-800 disabled:opacity-60"
            >
              <LogOut className="h-4 w-4" />
              Ra ca
            </button>
          </div>
        </div>

        {/* Counter PIN quick clock-in/out */}
        <div className="rounded-2xl border border-roast-200 bg-gradient-to-br from-cream-50 to-white p-5 shadow-xs">
          <div className="flex items-center gap-2.5">
            <div className="flex h-10 w-10 items-center justify-center rounded-xl bg-roast-100 text-roast-800">
              <KeyRound className="h-5 w-5" />
            </div>
            <div>
              <h3 className="text-sm font-bold text-espresso-950">Chấm công nhanh tại quầy bằng mã PIN</h3>
              <p className="text-xs text-espresso-500">
                Nhập PIN 4–6 số của nhân viên — không đăng xuất thu ngân hiện tại
              </p>
            </div>
          </div>
          <input
            type="password"
            inputMode="numeric"
            maxLength={6}
            value={pin}
            onChange={(e) => setPin(e.target.value.replace(/\D/g, ''))}
            placeholder="Nhập mã PIN (4–6 số)"
            className="mt-3 w-full rounded-xl border border-cream-300 bg-white px-3 py-2 text-center text-base font-bold tracking-[0.4em] outline-none focus:border-roast-500"
          />
          <div className="mt-3 grid grid-cols-2 gap-2.5">
            <button
              type="button"
              disabled={pin.length < 4 || clockInMut.isPending}
              onClick={() => clockInMut.mutate(true)}
              className="inline-flex items-center justify-center gap-2 rounded-xl bg-roast-600 px-4 py-2.5 text-sm font-semibold text-white transition hover:bg-roast-700 disabled:opacity-50"
            >
              <LogIn className="h-4 w-4" />
              PIN Vào ca
            </button>
            <button
              type="button"
              disabled={pin.length < 4 || clockOutMut.isPending}
              onClick={() => clockOutMut.mutate(true)}
              className="inline-flex items-center justify-center gap-2 rounded-xl border border-roast-400 bg-white px-4 py-2.5 text-sm font-semibold text-roast-800 transition hover:bg-roast-50 disabled:opacity-50"
            >
              <LogOut className="h-4 w-4" />
              PIN Ra ca
            </button>
          </div>
        </div>
      </div>

      {/* Tabs */}
      <div className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-cream-200 bg-white p-4 shadow-xs">
        <div className="flex gap-1.5">
          <button
            type="button"
            onClick={() => setTab('schedule')}
            className={`inline-flex items-center gap-2 rounded-xl px-4 py-2 text-xs font-semibold transition sm:text-sm ${
              tab === 'schedule'
                ? 'bg-espresso-900 text-cream-50'
                : 'bg-cream-100 text-espresso-700 hover:bg-cream-200'
            }`}
          >
            <CalendarClock className="h-4 w-4" />
            Lịch phân ca tuần
          </button>
          <button
            type="button"
            onClick={() => setTab('attendance')}
            className={`inline-flex items-center gap-2 rounded-xl px-4 py-2 text-xs font-semibold transition sm:text-sm ${
              tab === 'attendance'
                ? 'bg-espresso-900 text-cream-50'
                : 'bg-cream-100 text-espresso-700 hover:bg-cream-200'
            }`}
          >
            <Users className="h-4 w-4" />
            {isMgr ? 'Chấm công & Bảng công / Lương' : 'Lịch sử chấm công của tôi'}
          </button>
        </div>

        {tab === 'schedule' ? (
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={() => setWeekStart(new Date(weekStart.getTime() - 7 * 86_400_000))}
              className="rounded-lg border border-cream-300 p-1.5 hover:bg-cream-100"
            >
              <ChevronLeft className="h-4 w-4" />
            </button>
            <span className="text-xs font-semibold text-espresso-800 tabular-nums">
              {weekDays[0]} → {weekDays[6]}
            </span>
            <button
              type="button"
              onClick={() => setWeekStart(new Date(weekStart.getTime() + 7 * 86_400_000))}
              className="rounded-lg border border-cream-300 p-1.5 hover:bg-cream-100"
            >
              <ChevronRight className="h-4 w-4" />
            </button>
            {isMgr && staffRows.length > 0 && (
              <button
                type="button"
                onClick={() =>
                  setShowAddSchedule({ workDate: todayDateInputValue(), userId: staffRows[0].user_id })
                }
                className="ml-2 inline-flex items-center gap-1.5 rounded-xl bg-roast-600 px-3 py-1.5 text-xs font-semibold text-white hover:bg-roast-700"
              >
                <Plus className="h-3.5 w-3.5" />
                Phân ca
              </button>
            )}
          </div>
        ) : (
          <div className="flex flex-wrap items-center gap-2">
            <input
              type="date"
              value={from}
              onChange={(e) => setFrom(e.target.value)}
              className="rounded-xl border border-cream-300 bg-cream-50 px-2.5 py-1.5 text-xs"
            />
            <span className="text-xs text-espresso-400">→</span>
            <input
              type="date"
              value={to}
              onChange={(e) => setTo(e.target.value)}
              className="rounded-xl border border-cream-300 bg-cream-50 px-2.5 py-1.5 text-xs"
            />
            {isMgr && (
              <button
                type="button"
                onClick={handleExportPayroll}
                className="inline-flex items-center gap-1.5 rounded-xl bg-emerald-600 px-3 py-1.5 text-xs font-semibold text-white hover:bg-emerald-700"
              >
                <Download className="h-3.5 w-3.5" />
                Xuất CSV Lương
              </button>
            )}
          </div>
        )}
      </div>

      {/* TAB: Weekly Schedule Grid */}
      {tab === 'schedule' && (
        <div className="overflow-x-auto rounded-2xl border border-cream-200 bg-white shadow-xs">
          <table className="min-w-[820px] w-full divide-y divide-cream-200 text-xs">
            <thead className="bg-cream-50">
              <tr>
                <th className="w-44 px-4 py-3 text-left font-semibold text-espresso-700">Nhân viên</th>
                {weekDays.map((day, idx) => (
                  <th
                    key={day}
                    className={`px-2 py-3 text-center font-semibold ${
                      day === todayDateInputValue()
                        ? 'bg-roast-50 text-roast-800'
                        : 'text-espresso-700'
                    }`}
                  >
                    <div>{WEEKDAY_LABELS[idx]}</div>
                    <div className="text-[11px] font-normal text-espresso-500">{day.slice(5)}</div>
                  </th>
                ))}
              </tr>
            </thead>
            <tbody className="divide-y divide-cream-100">
              {staffRows.map((st) => (
                <tr key={st.user_id}>
                  <td className="px-4 py-3 align-top">
                    <div className="font-semibold text-espresso-900">{st.full_name}</div>
                    <div className="text-[11px] text-espresso-500">
                      {roleShortLabel(st.role as 'admin' | 'manager' | 'cashier' | 'barista')}
                    </div>
                  </td>
                  {weekDays.map((day) => {
                    const cells = (schedulesQuery.data ?? []).filter(
                      (s) => s.user_id === st.user_id && s.work_date === day,
                    );
                    return (
                      <td
                        key={day}
                        className={`px-1.5 py-2 align-top ${
                          day === todayDateInputValue() ? 'bg-roast-50/40' : ''
                        }`}
                      >
                        <div className="space-y-1">
                          {cells.map((c) => {
                            const meta = WORK_SHIFT_META[c.shift_name];
                            return (
                              <div
                                key={c.id}
                                className={`group relative rounded-lg px-2 py-1 text-[11px] ${meta.chipClass}`}
                              >
                                <div className="font-bold">{meta.label}</div>
                                <div className="opacity-80">
                                  {c.start_time}–{c.end_time}
                                </div>
                                {isMgr && (
                                  <button
                                    type="button"
                                    onClick={() => deleteSchedMut.mutate(c.id)}
                                    className="absolute top-1 right-1 hidden rounded p-0.5 text-rose-700 hover:bg-white/80 group-hover:inline-flex"
                                    title="Xóa ca"
                                  >
                                    <Trash2 className="h-3 w-3" />
                                  </button>
                                )}
                              </div>
                            );
                          })}
                          {isMgr && (
                            <button
                              type="button"
                              onClick={() => setShowAddSchedule({ workDate: day, userId: st.user_id })}
                              className="w-full rounded-lg border border-dashed border-cream-300 py-1 text-[10px] font-medium text-espresso-400 transition hover:border-roast-400 hover:text-roast-700"
                            >
                              + Ca
                            </button>
                          )}
                        </div>
                      </td>
                    );
                  })}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}

      {/* TAB: Attendance & Payroll */}
      {tab === 'attendance' && (
        <div className="space-y-5">
          {isMgr && payrollQuery.data && (
            <div className="rounded-2xl border border-cream-200 bg-white shadow-xs">
              <div className="flex flex-wrap items-center justify-between gap-2 border-b border-cream-200 px-5 py-4">
                <div>
                  <h3 className="text-sm font-bold text-espresso-950">Bảng công &amp; Quỹ lương ước tính</h3>
                  <p className="text-xs text-espresso-500">
                    Tổng giờ công: <strong>{payrollQuery.data.total_worked_hours.toFixed(2)} giờ</strong> · Tổng lương ước tính:{' '}
                    <strong className="text-roast-700">
                      {formatVnd(payrollQuery.data.total_estimated_payroll)}
                    </strong>
                  </p>
                </div>
              </div>
              <div className="overflow-x-auto">
                <table className="min-w-full divide-y divide-cream-100 text-sm">
                  <thead className="bg-cream-50 text-left text-xs font-semibold text-espresso-600">
                    <tr>
                      <th className="px-4 py-3">Nhân viên</th>
                      <th className="px-4 py-3">Loại hình</th>
                      <th className="px-4 py-3 text-right">Đơn giá / Lương tháng</th>
                      <th className="px-4 py-3 text-right">Số buổi / Ngày</th>
                      <th className="px-4 py-3 text-right">Giờ công</th>
                      <th className="px-4 py-3 text-right">Lương ước tính</th>
                      <th className="px-4 py-3 text-right">Hồ sơ</th>
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-cream-100">
                    {payrollQuery.data.items.map((item) => {
                      const profile = profilesQuery.data?.find((p) => p.user_id === item.user_id);
                      return (
                        <tr key={item.user_id} className="hover:bg-cream-50/60">
                          <td className="px-4 py-3">
                            <div className="font-semibold text-espresso-900">{item.full_name}</div>
                            <div className="text-xs text-espresso-500">
                              {roleShortLabel(item.role)} · @{item.username}
                            </div>
                          </td>
                          <td className="px-4 py-3">
                            <span
                              className={`inline-flex rounded-full px-2 py-0.5 text-[11px] font-semibold ${
                                EMPLOYMENT_TYPE_META[item.employment_type].badgeClass
                              }`}
                            >
                              {EMPLOYMENT_TYPE_META[item.employment_type].label}
                            </span>
                          </td>
                          <td className="px-4 py-3 text-right text-xs tabular-nums">
                            {item.employment_type === 'part_time'
                              ? `${formatVnd(item.hourly_rate)}/giờ`
                              : `${formatVnd(item.monthly_salary)}/tháng`}
                            {item.monthly_allowance > 0 && (
                              <div className="text-[11px] text-espresso-500">
                                PC: {formatVnd(item.monthly_allowance)}
                              </div>
                            )}
                          </td>
                          <td className="px-4 py-3 text-right text-xs tabular-nums">
                            {item.session_count} buổi / {item.attendance_days} ngày
                            {item.open_sessions_count > 0 && (
                              <div className="text-[11px] font-semibold text-amber-700">
                                ({item.open_sessions_count} đang mở)
                              </div>
                            )}
                          </td>
                          <td className="px-4 py-3 text-right font-semibold tabular-nums">
                            {item.worked_hours.toFixed(2)}h
                          </td>
                          <td className="px-4 py-3 text-right font-bold text-emerald-700 tabular-nums">
                            {formatVnd(item.estimated_wage)}
                          </td>
                          <td className="px-4 py-3 text-right">
                            {profile && (
                              <button
                                type="button"
                                onClick={() => setEditingProfile(profile)}
                                className="rounded-lg p-1.5 text-espresso-600 hover:bg-cream-200"
                                title="Chỉnh hồ sơ lương"
                              >
                                <Pencil className="h-4 w-4" />
                              </button>
                            )}
                          </td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              </div>
            </div>
          )}

          {/* Attendance History */}
          <div className="rounded-2xl border border-cream-200 bg-white shadow-xs">
            <div className="border-b border-cream-200 px-5 py-3.5">
              <h3 className="text-sm font-bold text-espresso-950">Chi tiết chấm công vào / ra ca</h3>
            </div>
            <div className="overflow-x-auto">
              <table className="min-w-full divide-y divide-cream-100 text-sm">
                <thead className="bg-cream-50 text-left text-xs font-semibold text-espresso-600">
                  <tr>
                    <th className="px-4 py-3">Ngày</th>
                    <th className="px-4 py-3">Nhân viên</th>
                    <th className="px-4 py-3">Vào ca</th>
                    <th className="px-4 py-3">Ra ca</th>
                    <th className="px-4 py-3 text-right">Tổng thời gian</th>
                    <th className="px-4 py-3">Hình thức</th>
                    <th className="px-4 py-3">Ghi chú</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-cream-100">
                  {(attendanceQuery.data ?? []).length === 0 ? (
                    <tr>
                      <td colSpan={7} className="px-4 py-8 text-center text-sm text-espresso-500">
                        Chưa có bản ghi chấm công nào trong khoảng thời gian này.
                      </td>
                    </tr>
                  ) : (
                    (attendanceQuery.data ?? []).map((a) => (
                      <tr key={a.id} className="hover:bg-cream-50/60">
                        <td className="px-4 py-3 text-xs font-medium text-espresso-700">{a.work_date}</td>
                        <td className="px-4 py-3 text-xs font-semibold text-espresso-900">
                          {a.user_full_name}
                        </td>
                        <td className="px-4 py-3 text-xs tabular-nums">
                          {formatDateTimeVN(a.clock_in_at).slice(11)}
                        </td>
                        <td className="px-4 py-3 text-xs tabular-nums">
                          {a.clock_out_at ? (
                            formatDateTimeVN(a.clock_out_at).slice(11)
                          ) : (
                            <span className="rounded-full bg-amber-100 px-2 py-0.5 text-[10px] font-semibold text-amber-800">
                              Đang trong ca
                            </span>
                          )}
                        </td>
                        <td className="px-4 py-3 text-right text-xs font-semibold tabular-nums">
                          {a.clock_out_at ? formatMinutesToHoursText(a.worked_minutes) : '—'}
                        </td>
                        <td className="px-4 py-3">
                          <span
                            className={`rounded-full px-2 py-0.5 text-[10px] font-semibold ${
                              a.clock_in_method === 'pin'
                                ? 'bg-roast-100 text-roast-800'
                                : 'bg-sky-50 text-sky-700'
                            }`}
                          >
                            {a.clock_in_method === 'pin' ? 'PIN quầy' : 'Web'}
                          </span>
                        </td>
                        <td className="px-4 py-3 text-xs text-espresso-500">{a.note || '—'}</td>
                      </tr>
                    ))
                  )}
                </tbody>
              </table>
            </div>
          </div>
        </div>
      )}

      {/* Modal: Create Schedule */}
      {showAddSchedule && (
        <AddScheduleModal
          defaultDate={showAddSchedule.workDate}
          defaultUserId={showAddSchedule.userId}
          staff={staffRows}
          onClose={() => setShowAddSchedule(null)}
          onSaved={() => {
            setShowAddSchedule(null);
            invalidateHr();
            showMsg('ok', 'Đã thêm lịch phân ca.');
          }}
          onError={(m) => showMsg('err', m)}
        />
      )}

      {/* Modal: Edit Staff Profile */}
      {editingProfile && (
        <StaffProfileModal
          profile={editingProfile}
          onClose={() => setEditingProfile(null)}
          onSaved={() => {
            setEditingProfile(null);
            invalidateHr();
            showMsg('ok', 'Đã cập nhật hồ sơ lương nhân viên.');
          }}
          onError={(m) => showMsg('err', m)}
        />
      )}
    </div>
  );
}

function AddScheduleModal({
  defaultDate,
  defaultUserId,
  staff,
  onClose,
  onSaved,
  onError,
}: {
  defaultDate: string;
  defaultUserId: string;
  staff: { user_id: string; full_name: string }[];
  onClose: () => void;
  onSaved: () => void;
  onError: (m: string) => void;
}) {
  const [userId, setUserId] = useState(defaultUserId);
  const [workDate, setWorkDate] = useState(defaultDate);
  const [shiftName, setShiftName] = useState<WorkShiftName>('morning');
  const [startTime, setStartTime] = useState(WORK_SHIFT_META.morning.start);
  const [endTime, setEndTime] = useState(WORK_SHIFT_META.morning.end);
  const [note, setNote] = useState('');

  const mut = useMutation({
    mutationFn: () =>
      api.createSchedule({
        user_id: userId,
        work_date: workDate,
        shift_name: shiftName,
        start_time: startTime,
        end_time: endTime,
        note,
      }),
    onSuccess: onSaved,
    onError: (e) => onError(e instanceof ApiError ? e.message : 'Tạo ca thất bại.'),
  });

  const handleShiftChange = (s: WorkShiftName) => {
    setShiftName(s);
    setStartTime(WORK_SHIFT_META[s].start);
    setEndTime(WORK_SHIFT_META[s].end);
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4 backdrop-blur-xs">
      <div className="w-full max-w-md rounded-2xl border border-cream-200 bg-white p-5 shadow-2xl">
        <div className="mb-4 flex items-center justify-between border-b border-cream-100 pb-3">
          <h3 className="text-base font-bold text-espresso-950">Phân ca làm việc</h3>
          <button type="button" onClick={onClose} className="rounded-lg p-1 text-espresso-500 hover:bg-cream-100">
            <X className="h-5 w-5" />
          </button>
        </div>
        <form
          onSubmit={(e: FormEvent) => {
            e.preventDefault();
            mut.mutate();
          }}
          className="space-y-3"
        >
          <div>
            <label className="mb-1 block text-xs font-semibold text-espresso-700">Nhân viên</label>
            <select value={userId} onChange={(e) => setUserId(e.target.value)} className="w-full rounded-xl border border-cream-300 px-3 py-2 text-sm">
              {staff.map((s) => (
                <option key={s.user_id} value={s.user_id}>
                  {s.full_name}
                </option>
              ))}
            </select>
          </div>
          <div className="grid grid-cols-2 gap-3">
            <div>
              <label className="mb-1 block text-xs font-semibold text-espresso-700">Ngày làm</label>
              <input required type="date" value={workDate} onChange={(e) => setWorkDate(e.target.value)} className="w-full rounded-xl border border-cream-300 px-3 py-2 text-sm" />
            </div>
            <div>
              <label className="mb-1 block text-xs font-semibold text-espresso-700">Ca làm</label>
              <select value={shiftName} onChange={(e) => handleShiftChange(e.target.value as WorkShiftName)} className="w-full rounded-xl border border-cream-300 px-3 py-2 text-sm">
                {Object.entries(WORK_SHIFT_META).map(([k, v]) => (
                  <option key={k} value={k}>
                    {v.label} ({v.time})
                  </option>
                ))}
              </select>
            </div>
          </div>
          <div className="grid grid-cols-2 gap-3">
            <div>
              <label className="mb-1 block text-xs font-semibold text-espresso-700">Giờ bắt đầu</label>
              <input required type="time" value={startTime} onChange={(e) => setStartTime(e.target.value)} className="w-full rounded-xl border border-cream-300 px-3 py-2 text-sm" />
            </div>
            <div>
              <label className="mb-1 block text-xs font-semibold text-espresso-700">Giờ kết thúc</label>
              <input required type="time" value={endTime} onChange={(e) => setEndTime(e.target.value)} className="w-full rounded-xl border border-cream-300 px-3 py-2 text-sm" />
            </div>
          </div>
          <div>
            <label className="mb-1 block text-xs font-semibold text-espresso-700">Ghi chú</label>
            <input value={note} onChange={(e) => setNote(e.target.value)} className="w-full rounded-xl border border-cream-300 px-3 py-2 text-sm" />
          </div>
          <div className="flex justify-end gap-2 pt-2">
            <button type="button" onClick={onClose} className="rounded-xl border border-cream-300 px-4 py-2 text-xs font-semibold">
              Hủy
            </button>
            <button disabled={mut.isPending} type="submit" className="rounded-xl bg-roast-600 px-4 py-2 text-xs font-semibold text-white">
              Lưu ca
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}

function StaffProfileModal({
  profile,
  onClose,
  onSaved,
  onError,
}: {
  profile: StaffProfileView;
  onClose: () => void;
  onSaved: () => void;
  onError: (m: string) => void;
}) {
  const [empType, setEmpType] = useState<EmploymentType>(profile.employment_type);
  const [hourlyRate, setHourlyRate] = useState(String(profile.hourly_rate));
  const [monthlySalary, setMonthlySalary] = useState(String(profile.monthly_salary));
  const [allowance, setAllowance] = useState(String(profile.monthly_allowance));
  const [stdHours, setStdHours] = useState(String(profile.standard_hours_per_month));
  const [bankInfo, setBankInfo] = useState(profile.bank_info);
  const [notes, setNotes] = useState(profile.notes);

  const mut = useMutation({
    mutationFn: () =>
      api.upsertStaffProfile(profile.user_id, {
        employment_type: empType,
        hourly_rate: Number(hourlyRate) || 0,
        monthly_salary: Number(monthlySalary) || 0,
        monthly_allowance: Number(allowance) || 0,
        standard_hours_per_month: Math.max(1, Number(stdHours) || 208),
        bank_info: bankInfo,
        notes,
      }),
    onSuccess: onSaved,
    onError: (e) => onError(e instanceof ApiError ? e.message : 'Cập nhật hồ sơ thất bại.'),
  });

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4 backdrop-blur-xs">
      <div className="w-full max-w-md rounded-2xl border border-cream-200 bg-white p-5 shadow-2xl">
        <div className="mb-4 flex items-center justify-between border-b border-cream-100 pb-3">
          <h3 className="text-base font-bold text-espresso-950">Hồ sơ lương — {profile.full_name}</h3>
          <button type="button" onClick={onClose} className="rounded-lg p-1 text-espresso-500 hover:bg-cream-100">
            <X className="h-5 w-5" />
          </button>
        </div>
        <form
          onSubmit={(e: FormEvent) => {
            e.preventDefault();
            mut.mutate();
          }}
          className="space-y-3"
        >
          <div>
            <label className="mb-1 block text-xs font-semibold text-espresso-700">Loại hình</label>
            <select value={empType} onChange={(e) => setEmpType(e.target.value as EmploymentType)} className="w-full rounded-xl border border-cream-300 px-3 py-2 text-sm">
              <option value="full_time">Toàn thời gian (Full-time)</option>
              <option value="part_time">Bán thời gian (Part-time)</option>
            </select>
          </div>
          <div className="grid grid-cols-2 gap-3">
            <div>
              <label className="mb-1 block text-xs font-semibold text-espresso-700">Lương giờ (VNĐ)</label>
              <input min={0} type="number" value={hourlyRate} onChange={(e) => setHourlyRate(e.target.value)} className="w-full rounded-xl border border-cream-300 px-3 py-2 text-sm" />
            </div>
            <div>
              <label className="mb-1 block text-xs font-semibold text-espresso-700">Lương tháng (VNĐ)</label>
              <input min={0} type="number" value={monthlySalary} onChange={(e) => setMonthlySalary(e.target.value)} className="w-full rounded-xl border border-cream-300 px-3 py-2 text-sm" />
            </div>
          </div>
          <div className="grid grid-cols-2 gap-3">
            <div>
              <label className="mb-1 block text-xs font-semibold text-espresso-700">Phụ cấp tháng (VNĐ)</label>
              <input min={0} type="number" value={allowance} onChange={(e) => setAllowance(e.target.value)} className="w-full rounded-xl border border-cream-300 px-3 py-2 text-sm" />
            </div>
            <div>
              <label className="mb-1 block text-xs font-semibold text-espresso-700">Giờ chuẩn / tháng</label>
              <input min={1} type="number" value={stdHours} onChange={(e) => setStdHours(e.target.value)} className="w-full rounded-xl border border-cream-300 px-3 py-2 text-sm" />
            </div>
          </div>
          <div>
            <label className="mb-1 block text-xs font-semibold text-espresso-700">Thông tin ngân hàng</label>
            <input value={bankInfo} onChange={(e) => setBankInfo(e.target.value)} placeholder="VD: MB Bank - 0123456789" className="w-full rounded-xl border border-cream-300 px-3 py-2 text-sm" />
          </div>
          <div>
            <label className="mb-1 block text-xs font-semibold text-espresso-700">Ghi chú</label>
            <input value={notes} onChange={(e) => setNotes(e.target.value)} className="w-full rounded-xl border border-cream-300 px-3 py-2 text-sm" />
          </div>
          <div className="flex justify-end gap-2 pt-2">
            <button type="button" onClick={onClose} className="rounded-xl border border-cream-300 px-4 py-2 text-xs font-semibold">
              Hủy
            </button>
            <button disabled={mut.isPending} type="submit" className="rounded-xl bg-roast-600 px-4 py-2 text-xs font-semibold text-white">
              Lưu hồ sơ
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}
