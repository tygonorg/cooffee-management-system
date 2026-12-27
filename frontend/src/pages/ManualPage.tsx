import { useEffect, useMemo, useState, type ReactNode } from 'react';
import { useQuery } from '@tanstack/react-query';
import {
  BookOpen,
  Search,
  ZoomIn,
  X,
  ChevronLeft,
  ChevronRight,
  Loader2,
  AlertCircle,
  Sparkles,
  Info,
  AlertTriangle,
  ShieldAlert,
  ArrowUp,
  Printer,
} from 'lucide-react';
import { useAuth } from '../contexts/AuthContext';
import { roleShortLabel } from '../utils/format';

interface ManualSection {
  id: string;
  number: string;
  title: string;
  rawBody: string;
}

interface LightboxImage {
  src: string;
  alt: string;
}

function slugifyHeading(text: string): string {
  return text
    .toLowerCase()
    .replace(/[`*_~]/g, '')
    .replace(/[^\p{L}\p{N}\s-]/gu, '')
    .trim()
    .replace(/\s+/g, '-');
}

function resolveManualImageSrc(rawSrc: string): string {
  if (rawSrc.startsWith('images/manual/')) {
    return `/manual-assets/images/${rawSrc.slice('images/manual/'.length)}`;
  }
  if (rawSrc.startsWith('./images/manual/')) {
    return `/manual-assets/images/${rawSrc.slice('./images/manual/'.length)}`;
  }
  return rawSrc;
}

function renderInline(
  text: string,
  onAnchorClick: (slug: string) => void,
  keyPrefix = 'in',
): ReactNode[] {
  const nodes: ReactNode[] = [];
  // Match links [label](href), inline code `code`, bold **text**, italic *text*
  const tokenRegex =
    /(\[[^\]]+\]\([^)]+\)|`[^`]+`|\*\*[^*]+\*\*|\*[^*\s][^*]*\*)/g;
  let lastIdx = 0;
  let match: RegExpExecArray | null;
  let partIdx = 0;

  while ((match = tokenRegex.exec(text)) !== null) {
    if (match.index > lastIdx) {
      nodes.push(text.slice(lastIdx, match.index));
    }
    const token = match[0];
    const key = `${keyPrefix}-${partIdx++}`;

    if (token.startsWith('[')) {
      const m = /^\[([^\]]+)\]\(([^)]+)\)$/.exec(token);
      if (m) {
        const [, label, href] = m;
        if (href.startsWith('#')) {
          const targetId = href.slice(1);
          nodes.push(
            <button
              key={key}
              type="button"
              onClick={() => onAnchorClick(targetId)}
              className="font-medium text-roast-700 underline decoration-roast-300 underline-offset-2 hover:text-roast-900"
            >
              {renderInline(label, onAnchorClick, `${key}-l`)}
            </button>,
          );
        } else if (href.startsWith('http://') || href.startsWith('https://')) {
          nodes.push(
            <a
              key={key}
              href={href}
              target="_blank"
              rel="noreferrer"
              className="font-medium text-roast-700 underline decoration-roast-300 underline-offset-2 hover:text-roast-900"
            >
              {label}
            </a>,
          );
        } else {
          nodes.push(
            <span key={key} className="font-medium text-espresso-800">
              {label}
            </span>,
          );
        }
      }
    } else if (token.startsWith('`')) {
      nodes.push(
        <code
          key={key}
          className="rounded-md bg-cream-100 px-1.5 py-0.5 font-mono text-[12px] font-medium text-espresso-800 ring-1 ring-cream-200"
        >
          {token.slice(1, -1)}
        </code>,
      );
    } else if (token.startsWith('**')) {
      nodes.push(
        <strong key={key} className="font-semibold text-espresso-950">
          {renderInline(token.slice(2, -2), onAnchorClick, `${key}-b`)}
        </strong>,
      );
    } else if (token.startsWith('*')) {
      nodes.push(
        <em key={key} className="italic text-espresso-700">
          {token.slice(1, -1)}
        </em>,
      );
    }
    lastIdx = tokenRegex.lastIndex;
  }

  if (lastIdx < text.length) {
    nodes.push(text.slice(lastIdx));
  }
  return nodes;
}

function parseTableCells(line: string): string[] {
  const trimmed = line.trim().replace(/^\|/, '').replace(/\|$/, '');
  return trimmed.split('|').map((c) => c.trim());
}

function isTableSeparator(line: string): boolean {
  const trimmed = line.trim();
  if (!trimmed.includes('|') || !trimmed.includes('-')) return false;
  const cells = parseTableCells(trimmed);
  return cells.length > 0 && cells.every((c) => /^:?-{2,}:?$/.test(c));
}

function renderMarkdownBlocks(
  markdown: string,
  onAnchorClick: (slug: string) => void,
  onOpenImage: (img: LightboxImage) => void,
  blockKeyPrefix: string,
): ReactNode[] {
  const lines = markdown.replace(/\r\n/g, '\n').split('\n');
  const elements: ReactNode[] = [];
  let i = 0;
  let k = 0;

  while (i < lines.length) {
    const line = lines[i];
    const trimmed = line.trim();

    if (!trimmed) {
      i += 1;
      continue;
    }

    // Horizontal rule
    if (/^-{3,}$/.test(trimmed) || /^\*{3,}$/.test(trimmed)) {
      elements.push(
        <hr key={`${blockKeyPrefix}-hr-${k++}`} className="my-5 border-cream-200" />,
      );
      i += 1;
      continue;
    }

    // Fenced code block
    if (trimmed.startsWith('```')) {
      const codeLines: string[] = [];
      i += 1;
      while (i < lines.length && !lines[i].trim().startsWith('```')) {
        codeLines.push(lines[i]);
        i += 1;
      }
      if (i < lines.length) i += 1;
      elements.push(
        <pre
          key={`${blockKeyPrefix}-pre-${k++}`}
          className="my-3 overflow-x-auto rounded-xl bg-espresso-950 p-4 font-mono text-xs leading-relaxed text-cream-100"
        >
          <code>{codeLines.join('\n')}</code>
        </pre>,
      );
      continue;
    }

    // Headings h3 / h4 (h2 is handled at section level)
    const hMatch = /^(#{3,4})\s+(.+)$/.exec(trimmed);
    if (hMatch) {
      const level = hMatch[1].length;
      const title = hMatch[2].trim();
      const id = slugifyHeading(title);
      if (level === 3) {
        elements.push(
          <h3
            key={`${blockKeyPrefix}-h3-${k++}`}
            id={id}
            className="mt-6 mb-2.5 scroll-mt-24 text-base font-bold text-espresso-900"
          >
            {renderInline(title, onAnchorClick, `${blockKeyPrefix}-h3i-${k}`)}
          </h3>,
        );
      } else {
        elements.push(
          <h4
            key={`${blockKeyPrefix}-h4-${k++}`}
            id={id}
            className="mt-4 mb-2 scroll-mt-24 text-sm font-bold text-espresso-800"
          >
            {renderInline(title, onAnchorClick, `${blockKeyPrefix}-h4i-${k}`)}
          </h4>,
        );
      }
      i += 1;
      continue;
    }

    // Standalone Image ![alt](src)
    const imgMatch = /^!\[([^\]]*)\]\(([^)]+)\)$/.exec(trimmed);
    if (imgMatch) {
      const alt = imgMatch[1].trim() || 'Ảnh minh họa thao tác';
      const src = resolveManualImageSrc(imgMatch[2].trim());
      elements.push(
        <figure
          key={`${blockKeyPrefix}-img-${k++}`}
          className="group my-5 overflow-hidden rounded-2xl border border-cream-200 bg-cream-50/70 shadow-sm transition hover:border-roast-300 hover:shadow-md"
        >
          <button
            type="button"
            onClick={() => onOpenImage({ src, alt })}
            className="relative block w-full cursor-zoom-in overflow-hidden bg-white text-left"
          >
            <img
              src={src}
              alt={alt}
              loading="lazy"
              className="mx-auto max-h-[540px] w-auto max-w-full object-contain transition duration-200 group-hover:scale-[1.005]"
            />
            <span className="absolute right-3 bottom-3 inline-flex items-center gap-1.5 rounded-full bg-espresso-950/80 px-3 py-1.5 text-xs font-medium text-cream-50 opacity-90 shadow backdrop-blur-xs transition group-hover:bg-roast-600">
              <ZoomIn className="h-3.5 w-3.5" />
              Phóng to
            </span>
          </button>
          <figcaption className="border-t border-cream-200 bg-white px-4 py-2.5 text-center text-xs font-medium text-espresso-600">
            {alt}
          </figcaption>
        </figure>,
      );
      i += 1;
      continue;
    }

    // Blockquote / GitHub Alert
    if (trimmed.startsWith('>')) {
      const quoteLines: string[] = [];
      while (i < lines.length && lines[i].trim().startsWith('>')) {
        quoteLines.push(lines[i].trim().replace(/^>\s?/, ''));
        i += 1;
      }
      const firstLine = quoteLines[0] ?? '';
      const alertMatch = /^\[!(TIP|NOTE|IMPORTANT|WARNING|CAUTION)\]\s*(.*)$/i.exec(
        firstLine,
      );

      let variant: 'tip' | 'note' | 'important' | 'warning' | 'caution' | 'quote' =
        'quote';
      let bodyLines = quoteLines;
      if (alertMatch) {
        variant = alertMatch[1].toLowerCase() as typeof variant;
        bodyLines = alertMatch[2] ? [alertMatch[2], ...quoteLines.slice(1)] : quoteLines.slice(1);
      }

      const styles = {
        tip: {
          wrap: 'border-emerald-200 bg-emerald-50/70 text-emerald-950',
          label: 'Mẹo vận hành',
          icon: <Sparkles className="h-4 w-4 text-emerald-600" />,
        },
        note: {
          wrap: 'border-sky-200 bg-sky-50/70 text-sky-950',
          label: 'Ghi chú',
          icon: <Info className="h-4 w-4 text-sky-600" />,
        },
        important: {
          wrap: 'border-roast-200 bg-roast-50/80 text-espresso-950',
          label: 'Quan trọng',
          icon: <Info className="h-4 w-4 text-roast-700" />,
        },
        warning: {
          wrap: 'border-amber-300 bg-amber-50/80 text-amber-950',
          label: 'Lưu ý quan trọng',
          icon: <AlertTriangle className="h-4 w-4 text-amber-600" />,
        },
        caution: {
          wrap: 'border-rose-200 bg-rose-50/80 text-rose-950',
          label: 'Cảnh báo',
          icon: <ShieldAlert className="h-4 w-4 text-rose-600" />,
        },
        quote: {
          wrap: 'border-cream-300 bg-cream-50 text-espresso-800',
          label: '',
          icon: null,
        },
      }[variant];

      elements.push(
        <div
          key={`${blockKeyPrefix}-q-${k++}`}
          className={`my-4 rounded-xl border p-4 text-sm leading-relaxed ${styles.wrap}`}
        >
          {styles.label && (
            <div className="mb-1.5 flex items-center gap-2 text-xs font-bold tracking-wide uppercase">
              {styles.icon}
              <span>{styles.label}</span>
            </div>
          )}
          <div className="space-y-1.5">
            {bodyLines
              .filter((l) => l.trim().length > 0)
              .map((l, idx) => (
                <p key={idx}>
                  {renderInline(l, onAnchorClick, `${blockKeyPrefix}-qi-${k}-${idx}`)}
                </p>
              ))}
          </div>
        </div>,
      );
      continue;
    }

    // Markdown Table
    if (
      trimmed.includes('|') &&
      i + 1 < lines.length &&
      isTableSeparator(lines[i + 1])
    ) {
      const headers = parseTableCells(lines[i]);
      i += 2;
      const rows: string[][] = [];
      while (i < lines.length && lines[i].trim().includes('|')) {
        rows.push(parseTableCells(lines[i]));
        i += 1;
      }
      elements.push(
        <div
          key={`${blockKeyPrefix}-tbl-${k++}`}
          className="my-4 overflow-x-auto rounded-xl border border-cream-200 bg-white"
        >
          <table className="min-w-full divide-y divide-cream-200 text-left text-xs sm:text-sm">
            <thead className="bg-cream-100/80 text-espresso-800">
              <tr>
                {headers.map((h, hIdx) => (
                  <th key={hIdx} className="px-3.5 py-2.5 font-semibold whitespace-nowrap">
                    {renderInline(h, onAnchorClick, `${blockKeyPrefix}-th-${k}-${hIdx}`)}
                  </th>
                ))}
              </tr>
            </thead>
            <tbody className="divide-y divide-cream-100 text-espresso-700">
              {rows.map((row, rIdx) => (
                <tr key={rIdx} className="hover:bg-cream-50/70">
                  {headers.map((_, cIdx) => (
                    <td key={cIdx} className="px-3.5 py-2.5 align-top leading-relaxed">
                      {renderInline(
                        row[cIdx] ?? '',
                        onAnchorClick,
                        `${blockKeyPrefix}-td-${k}-${rIdx}-${cIdx}`,
                      )}
                    </td>
                  ))}
                </tr>
              ))}
            </tbody>
          </table>
        </div>,
      );
      continue;
    }

    // Ordered List (1. 2. 3.)
    if (/^\d+\.\s+/.test(trimmed)) {
      const items: { text: string; subItems: string[] }[] = [];
      while (i < lines.length) {
        const cur = lines[i];
        const curTrim = cur.trim();
        const olMatch = /^\d+\.\s+(.+)$/.exec(curTrim);
        if (olMatch) {
          items.push({ text: olMatch[1], subItems: [] });
          i += 1;
        } else if (/^\s+[-*]\s+(.+)$/.test(cur) && items.length > 0) {
          const subMatch = /^\s+[-*]\s+(.+)$/.exec(cur);
          if (subMatch) items[items.length - 1].subItems.push(subMatch[1]);
          i += 1;
        } else {
          break;
        }
      }
      elements.push(
        <ol
          key={`${blockKeyPrefix}-ol-${k++}`}
          className="my-3 list-decimal space-y-2 pl-5 text-sm leading-relaxed text-espresso-800 marker:font-semibold marker:text-roast-700"
        >
          {items.map((item, idx) => (
            <li key={idx}>
              <span>{renderInline(item.text, onAnchorClick, `${blockKeyPrefix}-oli-${k}-${idx}`)}</span>
              {item.subItems.length > 0 && (
                <ul className="mt-1.5 list-disc space-y-1 pl-5 text-espresso-700 marker:text-roast-500">
                  {item.subItems.map((sub, sIdx) => (
                    <li key={sIdx}>
                      {renderInline(sub, onAnchorClick, `${blockKeyPrefix}-ols-${k}-${idx}-${sIdx}`)}
                    </li>
                  ))}
                </ul>
              )}
            </li>
          ))}
        </ol>,
      );
      continue;
    }

    // Unordered List (- / *)
    if (/^[-*]\s+/.test(trimmed)) {
      const items: { text: string; subItems: string[] }[] = [];
      while (i < lines.length) {
        const cur = lines[i];
        const ulMatch = /^[-*]\s+(.+)$/.exec(cur);
        const subMatch = /^\s{2,}[-*]\s+(.+)$/.exec(cur);
        if (ulMatch) {
          items.push({ text: ulMatch[1], subItems: [] });
          i += 1;
        } else if (subMatch && items.length > 0) {
          items[items.length - 1].subItems.push(subMatch[1]);
          i += 1;
        } else {
          break;
        }
      }
      elements.push(
        <ul
          key={`${blockKeyPrefix}-ul-${k++}`}
          className="my-3 list-disc space-y-1.5 pl-5 text-sm leading-relaxed text-espresso-800 marker:text-roast-500"
        >
          {items.map((item, idx) => (
            <li key={idx}>
              <span>{renderInline(item.text, onAnchorClick, `${blockKeyPrefix}-uli-${k}-${idx}`)}</span>
              {item.subItems.length > 0 && (
                <ul className="mt-1 list-circle space-y-1 pl-5 text-espresso-700">
                  {item.subItems.map((sub, sIdx) => (
                    <li key={sIdx}>
                      {renderInline(sub, onAnchorClick, `${blockKeyPrefix}-uls-${k}-${idx}-${sIdx}`)}
                    </li>
                  ))}
                </ul>
              )}
            </li>
          ))}
        </ul>,
      );
      continue;
    }

    // Paragraph (join consecutive plain text lines)
    const paraLines: string[] = [];
    while (i < lines.length) {
      const cur = lines[i].trim();
      if (
        !cur ||
        cur.startsWith('#') ||
        cur.startsWith('>') ||
        cur.startsWith('```') ||
        /^!\[/.test(cur) ||
        /^[-*]\s+/.test(cur) ||
        /^\d+\.\s+/.test(cur) ||
        /^-{3,}$/.test(cur) ||
        (cur.includes('|') && i + 1 < lines.length && isTableSeparator(lines[i + 1]))
      ) {
        break;
      }
      paraLines.push(cur);
      i += 1;
    }
    if (paraLines.length > 0) {
      elements.push(
        <p
          key={`${blockKeyPrefix}-p-${k++}`}
          className="my-2.5 text-sm leading-relaxed text-espresso-700"
        >
          {renderInline(paraLines.join(' '), onAnchorClick, `${blockKeyPrefix}-pi-${k}`)}
        </p>,
      );
    } else {
      i += 1;
    }
  }

  return elements;
}

function parseManualSections(markdown: string): {
  intro: string;
  sections: ManualSection[];
  allImages: LightboxImage[];
} {
  const normalized = markdown.replace(/\r\n/g, '\n');
  const allImages: LightboxImage[] = [];
  const imgScan = /^!\[([^\]]*)\]\(([^)]+)\)$/gm;
  let m: RegExpExecArray | null;
  while ((m = imgScan.exec(normalized)) !== null) {
    allImages.push({
      alt: m[1].trim() || 'Ảnh minh họa thao tác',
      src: resolveManualImageSrc(m[2].trim()),
    });
  }

  // Split by level-2 headings `## `
  const parts = normalized.split(/^## /m);
  const intro = parts[0] ?? '';
  const sections: ManualSection[] = [];

  for (const part of parts.slice(1)) {
    const firstNewline = part.indexOf('\n');
    const heading = (firstNewline === -1 ? part : part.slice(0, firstNewline)).trim();
    const rawBody = firstNewline === -1 ? '' : part.slice(firstNewline + 1);
    // Skip the static Markdown "Mục lục" section because we render an interactive sidebar TOC
    if (heading.toLowerCase() === 'mục lục') continue;

    const numMatch = /^(\d+)\.\s+(.+)$/.exec(heading);
    sections.push({
      id: slugifyHeading(heading),
      number: numMatch ? numMatch[1] : '',
      title: numMatch ? numMatch[2] : heading,
      rawBody,
    });
  }

  return { intro, sections, allImages };
}

const ROLE_SHORTCUTS: Record<
  string,
  { label: string; sectionNumbers: string[]; desc: string }
> = {
  all: {
    label: 'Tất cả (13 phần)',
    sectionNumbers: [],
    desc: 'Xem đầy đủ toàn bộ tài liệu hướng dẫn sử dụng hệ thống.',
  },
  cashier: {
    label: 'Thu ngân / Phục vụ',
    sectionNumbers: ['1', '2', '4', '5', '6', '7', '10', '12', '13'],
    desc: 'Tập trung bán hàng POS, sơ đồ bàn, duyệt QR, sổ tiền mặt, bàn giao ca & chấm công.',
  },
  barista: {
    label: 'Pha chế (Barista)',
    sectionNumbers: ['1', '2', '5', '8', '9', '11', '13'],
    desc: 'Tập trung quầy pha chế KDS realtime, báo hết món (86), công thức & chấm công.',
  },
  manager: {
    label: 'Quản lý ca',
    sectionNumbers: ['1', '2', '3', '4', '5', '6', '7', '8', '9', '10', '11', '12', '13'],
    desc: 'Quản lý vận hành toàn quán, kho/NCC, hoàn tiền, duyệt ca, tài chính & phân ca.',
  },
  admin: {
    label: 'Chủ quán (Admin)',
    sectionNumbers: ['1', '2', '3', '7', '8', '9', '10', '11', '12', '13'],
    desc: 'Tổng quan KPI, giá vốn BOM/WAC, báo cáo Lãi/Lỗ P&L, sổ quỹ, cài đặt VietQR & sao lưu DB.',
  },
};

export function ManualPage() {
  const { user } = useAuth();
  const [search, setSearch] = useState('');
  const [roleFilter, setRoleFilter] = useState<string>('all');
  const [activeSectionId, setActiveSectionId] = useState<string>('');
  const [lightboxIdx, setLightboxIdx] = useState<number | null>(null);

  const { data: markdown, isLoading, isError } = useQuery({
    queryKey: ['user-manual-md'],
    queryFn: async () => {
      const res = await fetch('/manual-assets/USER_MANUAL.md');
      if (!res.ok) throw new Error('Không thể tải tài liệu hướng dẫn sử dụng.');
      return res.text();
    },
    staleTime: Infinity,
  });

  const parsed = useMemo(
    () => (markdown ? parseManualSections(markdown) : null),
    [markdown],
  );

  const filteredSections = useMemo(() => {
    if (!parsed) return [];
    const roleRule = ROLE_SHORTCUTS[roleFilter];
    const q = search.trim().toLowerCase();
    return parsed.sections.filter((sec) => {
      if (
        roleRule &&
        roleRule.sectionNumbers.length > 0 &&
        !roleRule.sectionNumbers.includes(sec.number)
      ) {
        return false;
      }
      if (!q) return true;
      return (
        sec.title.toLowerCase().includes(q) ||
        sec.rawBody.toLowerCase().includes(q)
      );
    });
  }, [parsed, roleFilter, search]);

  useEffect(() => {
    if (lightboxIdx === null || !parsed) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setLightboxIdx(null);
      if (e.key === 'ArrowRight') {
        setLightboxIdx((cur) =>
          cur === null ? null : (cur + 1) % parsed.allImages.length,
        );
      }
      if (e.key === 'ArrowLeft') {
        setLightboxIdx((cur) =>
          cur === null
            ? null
            : (cur - 1 + parsed.allImages.length) % parsed.allImages.length,
        );
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [lightboxIdx, parsed]);

  const scrollToSection = (id: string) => {
    setActiveSectionId(id);
    const el = document.getElementById(id);
    if (el) {
      el.scrollIntoView({ behavior: 'smooth', block: 'start' });
    }
  };

  const openLightbox = (img: LightboxImage) => {
    if (!parsed) return;
    const idx = parsed.allImages.findIndex((item) => item.src === img.src);
    setLightboxIdx(idx >= 0 ? idx : 0);
  };

  if (isLoading) {
    return (
      <div className="flex items-center justify-center py-20 text-espresso-600">
        <Loader2 className="mr-2 h-5 w-5 animate-spin text-roast-600" />
        Đang tải tài liệu hướng dẫn sử dụng…
      </div>
    );
  }

  if (isError || !parsed) {
    return (
      <div className="flex items-start gap-3 rounded-2xl border border-rose-200 bg-rose-50 p-5 text-sm text-rose-800">
        <AlertCircle className="mt-0.5 h-5 w-5 shrink-0 text-rose-600" />
        <div>
          <p className="font-semibold">Không thể tải tài liệu hướng dẫn</p>
          <p className="mt-1">
            Vui lòng kiểm tra file tĩnh <code>/manual-assets/USER_MANUAL.md</code> hoặc tải lại trang.
          </p>
        </div>
      </div>
    );
  }

  const currentLightbox =
    lightboxIdx !== null ? parsed.allImages[lightboxIdx] : null;

  return (
    <div className="space-y-5">
      {/* Top Banner + Search & Role Filter */}
      <section className="rounded-2xl border border-cream-200 bg-white p-5 shadow-xs">
        <div className="flex flex-col gap-4 lg:flex-row lg:items-center lg:justify-between">
          <div className="flex items-start gap-3.5">
            <div className="flex h-11 w-11 shrink-0 items-center justify-center rounded-xl bg-roast-100 text-roast-700">
              <BookOpen className="h-5 w-5" />
            </div>
            <div>
              <h2 className="text-lg font-bold text-espresso-950">
                Hướng dẫn Sử dụng Hệ thống Quản lý Quán Cà Phê (v1.0)
              </h2>
              <p className="mt-0.5 text-xs text-espresso-500 sm:text-sm">
                Đầy đủ {parsed.sections.length} chuyên mục và {parsed.allImages.length} ảnh chụp màn hình thao tác thực tế — hỗ trợ đọc trực tiếp &amp; offline tại quán.
                {user && (
                  <>
                    {' '}
                    Bạn đang đăng nhập với vai trò{' '}
                    <strong className="text-espresso-800">{roleShortLabel(user.role)}</strong>.
                  </>
                )}
              </p>
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <div className="relative min-w-[230px] flex-1 sm:flex-none">
              <Search className="pointer-events-none absolute top-1/2 left-3 h-4 w-4 -translate-y-1/2 text-espresso-400" />
              <input
                type="text"
                value={search}
                onChange={(e) => setSearch(e.target.value)}
                placeholder="Tìm nhanh: VietQR, bàn giao ca, BOM, PIN…"
                className="w-full rounded-xl border border-cream-300 bg-cream-50/70 py-2 pr-8 pl-9 text-sm text-espresso-900 placeholder:text-espresso-400 focus:border-roast-500 focus:bg-white focus:outline-none"
              />
              {search && (
                <button
                  type="button"
                  onClick={() => setSearch('')}
                  className="absolute top-1/2 right-2.5 -translate-y-1/2 rounded p-0.5 text-espresso-400 hover:text-espresso-700"
                  aria-label="Xóa tìm kiếm"
                >
                  <X className="h-3.5 w-3.5" />
                </button>
              )}
            </div>
            <button
              type="button"
              onClick={() => window.print()}
              className="inline-flex items-center gap-1.5 rounded-xl border border-cream-300 bg-white px-3 py-2 text-xs font-semibold text-espresso-700 transition hover:bg-cream-100"
            >
              <Printer className="h-4 w-4 text-roast-600" />
              In hướng dẫn
            </button>
          </div>
        </div>

        {/* Role filter chips */}
        <div className="mt-4 flex flex-wrap items-center gap-2 border-t border-cream-100 pt-3.5">
          <span className="text-xs font-semibold text-espresso-500">
            Lọc theo vai trò:
          </span>
          {Object.entries(ROLE_SHORTCUTS).map(([key, item]) => {
            const active = roleFilter === key;
            const isMyRole = user?.role === key;
            return (
              <button
                key={key}
                type="button"
                onClick={() => setRoleFilter(key)}
                className={`inline-flex items-center gap-1.5 rounded-full px-3 py-1 text-xs font-semibold transition ${
                  active
                    ? 'bg-espresso-900 text-cream-50 shadow-xs'
                    : 'bg-cream-100 text-espresso-700 hover:bg-cream-200'
                }`}
              >
                <span>{item.label}</span>
                {isMyRole && (
                  <span
                    className={`rounded-full px-1.5 py-0.5 text-[10px] ${
                      active
                        ? 'bg-roast-500 text-espresso-950'
                        : 'bg-roast-200 text-espresso-900'
                    }`}
                  >
                    Vai trò của bạn
                  </span>
                )}
              </button>
            );
          })}
        </div>
        {ROLE_SHORTCUTS[roleFilter] && (
          <p className="mt-2 text-xs text-espresso-500">
            {ROLE_SHORTCUTS[roleFilter].desc}
          </p>
        )}
      </section>

      {/* Main 2-column layout: Sticky TOC + Content */}
      <div className="grid grid-cols-1 gap-6 xl:grid-cols-[270px_minmax(0,1fr)]">
        {/* Sticky Table of Contents */}
        <aside className="hidden xl:block">
          <div className="sticky top-24 max-h-[calc(100vh-7.5rem)] overflow-y-auto rounded-2xl border border-cream-200 bg-white p-4 shadow-xs">
            <p className="mb-3 text-xs font-bold tracking-wider text-espresso-500 uppercase">
              Mục lục ({filteredSections.length})
            </p>
            <nav className="space-y-1">
              {filteredSections.map((sec) => {
                const isActive = activeSectionId === sec.id;
                return (
                  <button
                    key={sec.id}
                    type="button"
                    onClick={() => scrollToSection(sec.id)}
                    className={`flex w-full items-start gap-2 rounded-xl px-2.5 py-2 text-left text-xs leading-snug font-medium transition ${
                      isActive
                        ? 'bg-roast-50 font-semibold text-roast-800 ring-1 ring-roast-200'
                        : 'text-espresso-600 hover:bg-cream-100 hover:text-espresso-950'
                    }`}
                  >
                    {sec.number && (
                      <span className="mt-0.5 inline-flex h-5 w-5 shrink-0 items-center justify-center rounded-md bg-cream-100 text-[10px] font-bold text-espresso-700 tabular-nums">
                        {sec.number}
                      </span>
                    )}
                    <span className="line-clamp-2">{sec.title}</span>
                  </button>
                );
              })}
            </nav>
            <button
              type="button"
              onClick={() => window.scrollTo({ top: 0, behavior: 'smooth' })}
              className="mt-4 flex w-full items-center justify-center gap-1.5 rounded-xl border border-cream-200 bg-cream-50 py-2 text-xs font-semibold text-espresso-700 hover:bg-cream-100"
            >
              <ArrowUp className="h-3.5 w-3.5" />
              Lên đầu trang
            </button>
          </div>
        </aside>

        {/* Sections content */}
        <div className="space-y-5">
          {/* Mobile / Tablet compact TOC */}
          <div className="rounded-2xl border border-cream-200 bg-white p-4 shadow-xs xl:hidden">
            <p className="mb-2.5 text-xs font-bold tracking-wider text-espresso-500 uppercase">
              Chuyển nhanh mục ({filteredSections.length})
            </p>
            <div className="flex flex-wrap gap-1.5">
              {filteredSections.map((sec) => (
                <button
                  key={sec.id}
                  type="button"
                  onClick={() => scrollToSection(sec.id)}
                  className="rounded-lg bg-cream-100 px-2.5 py-1 text-xs font-medium text-espresso-800 hover:bg-roast-100"
                >
                  {sec.number ? `${sec.number}. ` : ''}
                  {sec.title}
                </button>
              ))}
            </div>
          </div>

          {filteredSections.length === 0 ? (
            <div className="rounded-2xl border border-cream-200 bg-white p-10 text-center text-sm text-espresso-500">
              Không tìm thấy mục hướng dẫn nào khớp với từ khóa{' '}
              <strong className="text-espresso-800">"{search}"</strong>. Thử bỏ bộ lọc vai trò hoặc tìm từ khóa khác.
            </div>
          ) : (
            filteredSections.map((sec) => (
              <article
                key={sec.id}
                id={sec.id}
                className="scroll-mt-24 rounded-2xl border border-cream-200 bg-white p-5 shadow-xs sm:p-7"
              >
                <div className="mb-4 flex items-center gap-3 border-b border-cream-100 pb-3.5">
                  {sec.number && (
                    <span className="inline-flex h-8 w-8 shrink-0 items-center justify-center rounded-xl bg-espresso-900 text-sm font-bold text-roast-300 tabular-nums">
                      {sec.number}
                    </span>
                  )}
                  <h2 className="text-lg font-bold text-espresso-950 sm:text-xl">
                    {sec.title}
                  </h2>
                </div>
                <div>
                  {renderMarkdownBlocks(
                    sec.rawBody,
                    scrollToSection,
                    openLightbox,
                    `sec-${sec.id}`,
                  )}
                </div>
              </article>
            ))
          )}
        </div>
      </div>

      {/* Image Lightbox Modal */}
      {currentLightbox && lightboxIdx !== null && (
        <div
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/80 p-4 backdrop-blur-xs"
          onClick={() => setLightboxIdx(null)}
        >
          <div
            className="relative flex max-h-[92vh] max-w-6xl flex-col overflow-hidden rounded-2xl bg-espresso-950 shadow-2xl ring-1 ring-white/10"
            onClick={(e) => e.stopPropagation()}
          >
            <div className="flex items-center justify-between gap-4 border-b border-white/10 px-4 py-3 text-cream-100">
              <p className="truncate text-xs font-medium sm:text-sm">
                <span className="mr-2 rounded bg-white/10 px-2 py-0.5 text-xs tabular-nums">
                  {lightboxIdx + 1} / {parsed.allImages.length}
                </span>
                {currentLightbox.alt}
              </p>
              <button
                type="button"
                onClick={() => setLightboxIdx(null)}
                className="rounded-lg p-1.5 text-cream-200 hover:bg-white/10 hover:text-white"
                aria-label="Đóng ảnh phóng to"
              >
                <X className="h-5 w-5" />
              </button>
            </div>
            <div className="relative flex flex-1 items-center justify-center overflow-auto bg-black/40 p-3">
              <img
                src={currentLightbox.src}
                alt={currentLightbox.alt}
                className="max-h-[78vh] w-auto max-w-full rounded-lg object-contain"
              />
              {parsed.allImages.length > 1 && (
                <>
                  <button
                    type="button"
                    onClick={() =>
                      setLightboxIdx(
                        (lightboxIdx - 1 + parsed.allImages.length) %
                          parsed.allImages.length,
                      )
                    }
                    className="absolute left-3 rounded-full bg-espresso-950/80 p-2.5 text-white ring-1 ring-white/20 hover:bg-roast-600"
                    aria-label="Ảnh trước"
                  >
                    <ChevronLeft className="h-5 w-5" />
                  </button>
                  <button
                    type="button"
                    onClick={() =>
                      setLightboxIdx((lightboxIdx + 1) % parsed.allImages.length)
                    }
                    className="absolute right-3 rounded-full bg-espresso-950/80 p-2.5 text-white ring-1 ring-white/20 hover:bg-roast-600"
                    aria-label="Ảnh tiếp theo"
                  >
                    <ChevronRight className="h-5 w-5" />
                  </button>
                </>
              )}
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
