import { memo, useState, type ComponentPropsWithoutRef } from 'react';
import ReactMarkdown, { type Components } from 'react-markdown';
import remarkBreaks from 'remark-breaks';
import remarkGfm from 'remark-gfm';
import rehypeHighlight from 'rehype-highlight';
import rehypeRaw from 'rehype-raw';
import rehypeSanitize, { defaultSchema } from 'rehype-sanitize';
import { inTauri } from '../api';

const EXTRA_TAGS = [
  'details',
  'summary',
  'kbd',
  'sup',
  'sub',
  'br',
  'mark',
  'abbr',
  'table',
  'thead',
  'tbody',
  'tfoot',
  'tr',
  'th',
  'td',
];

const SANITIZE_SCHEMA: typeof defaultSchema = {
  ...defaultSchema,
  tagNames: Array.from(new Set([...(defaultSchema.tagNames ?? []), ...EXTRA_TAGS])),
  attributes: {
    ...defaultSchema.attributes,
    details: [...(defaultSchema.attributes?.details ?? []), 'open'],
    th: [...(defaultSchema.attributes?.th ?? []), 'colSpan', 'rowSpan', 'align'],
    td: [...(defaultSchema.attributes?.td ?? []), 'colSpan', 'rowSpan', 'align'],
    abbr: [...(defaultSchema.attributes?.abbr ?? []), 'title'],
    code: [...(defaultSchema.attributes?.code ?? []), ['className', /^language-[\w-]+$/]],
  },
};

const REMARK_PLUGINS = [remarkGfm, remarkBreaks];
const REHYPE_PLUGINS = [
  rehypeRaw,
  [rehypeSanitize, SANITIZE_SCHEMA],
  [rehypeHighlight, { detect: false, ignoreMissing: true }],
] as NonNullable<ComponentPropsWithoutRef<typeof ReactMarkdown>['rehypePlugins']>;

function safeExternalUrl(raw?: string): string | undefined {
  if (!raw) return undefined;
  const trimmed = raw.trim();
  return /^(https?:|mailto:)/i.test(trimmed) ? trimmed : undefined;
}

function MdLink({
  href,
  children,
  node: _node,
  ...rest
}: ComponentPropsWithoutRef<'a'> & { node?: unknown }) {
  const [copied, setCopied] = useState(false);
  const safeHref = safeExternalUrl(href);

  if (!safeHref) {
    return (
      <span className="lp-md-link is-disabled" title={href ? `已阻止应用内跳转：${href}` : undefined}>
        {children}
      </span>
    );
  }

  return (
    <a
      {...rest}
      href={safeHref}
      rel="noopener noreferrer"
      className={`lp-md-link${copied ? ' is-copied' : ''}`}
      title={inTauri ? `${safeHref}（点击复制链接，不跳转应用）` : safeHref}
      onClick={(e) => {
        e.preventDefault();
        if (!inTauri && /^https?:\/\//i.test(safeHref)) {
          window.open(safeHref, '_blank', 'noopener,noreferrer');
          return;
        }
        if (navigator.clipboard?.writeText) {
          void navigator.clipboard
            .writeText(safeHref)
            .then(() => {
              setCopied(true);
              window.setTimeout(() => setCopied(false), 1600);
            })
            .catch(() => {});
        }
      }}
    >
      {children}
    </a>
  );
}

const MD_COMPONENTS: Components = {
  a: MdLink,
  table: ({ children, node: _node, ...rest }) => (
    <div className="lp-md-table-wrap">
      <table {...rest}>{children}</table>
    </div>
  ),
};

type MarkdownProps = {
  text?: string | null;
  empty?: string;
  compact?: boolean;
  className?: string;
};

export const Markdown = memo(function Markdown({ text, empty, compact = false, className }: MarkdownProps) {
  if (!text?.trim()) {
    return empty ? <p className="lp-md-empty">{empty}</p> : null;
  }
  return (
    <div className={`lp-md${compact ? ' is-compact' : ''}${className ? ` ${className}` : ''}`}>
      <ReactMarkdown remarkPlugins={REMARK_PLUGINS} rehypePlugins={REHYPE_PLUGINS} components={MD_COMPONENTS}>
        {text}
      </ReactMarkdown>
    </div>
  );
});
