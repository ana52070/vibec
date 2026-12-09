import { memo, useEffect, useState } from 'react';
import { Handle, NodeResizer, Position, type Node, type NodeProps } from '@xyflow/react';
import ReactMarkdown from 'react-markdown';
import remarkGfm from 'remark-gfm';
import type { Draft } from '../api';
import { SIDES } from './edgeSides';

export interface FreeCardData extends Record<string, unknown> {
  draft: Draft;
  editing: boolean;
  issueId?: number;
  archived?: boolean;
  save: (d: Draft) => void;
}
export type FreeCardNode = Node<FreeCardData, 'free'>;

export default memo(function FreeCard({ data: d, selected }: NodeProps<FreeCardNode>) {
  const [edit, setEdit] = useState(!d.draft.text && d.editing);
  const [text, setText] = useState(d.draft.text ?? '');
  useEffect(() => {
    setText(d.draft.text ?? '');
    if (!d.editing) setEdit(false);
  }, [d.draft.text, d.editing]);
  const save = () => {
    setEdit(false);
    if (d.editing && text !== d.draft.text) d.save({ ...d.draft, text });
  };
  return (
    <div
      className={`fw-free-card ${d.editing ? '' : 'is-locked'}`}
      onDoubleClick={e => {
        e.stopPropagation();
        if (d.editing) setEdit(true);
      }}
    >
      <NodeResizer
        isVisible={selected && d.editing}
        minWidth={120}
        minHeight={80}
        onResizeEnd={(_, p) => {
          if (d.editing) d.save({ ...d.draft, x: p.x, y: p.y, w: p.width, h: p.height });
        }}
      />
      {SIDES.flatMap(side =>
        (['source', 'target'] as const).map(type => (
          <Handle
            key={`${type}:${side}`}
            id={`${type}:${side}`}
            type={type}
            position={side as Position}
            className={`fw-port fw-port-${type}`}
            isConnectable={d.editing}
          />
        )),
      )}
      {!d.editing && (d.issueId !== undefined || d.archived) && (
        <div
          className="fw-free-lock-badge"
          aria-label={d.issueId !== undefined ? `已提交至 #${d.issueId}，等待 PR` : '已归档自由卡片'}
        >
          {d.issueId !== undefined ? `#${d.issueId} · 待 PR` : '已归档'}
        </div>
      )}
      {edit ? (
        <textarea
          autoFocus
          className="nodrag nopan nowheel"
          aria-label="自由卡片文字"
          placeholder="写下需求…"
          value={text}
          onChange={e => setText(e.target.value)}
          onBlur={save}
          onKeyDown={e => {
            e.stopPropagation();
            if (e.key === 'Escape') {
              setText(d.draft.text ?? '');
              setEdit(false);
            }
            if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) save();
          }}
        />
      ) : (
        <div className="fw-free-markdown nowheel">
          <ReactMarkdown remarkPlugins={[remarkGfm]}>{text || '\u00a0'}</ReactMarkdown>
        </div>
      )}
    </div>
  );
});
