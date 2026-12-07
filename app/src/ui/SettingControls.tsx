import type { ComponentProps } from 'react';

export function SettingInput({ className = '', ...props }: ComponentProps<'input'>) {
  return <input {...props} className={`set-text ${className}`} />;
}

export function SettingTextarea(props: ComponentProps<'textarea'>) {
  return <textarea {...props} />;
}

export function Switch({ label, checked, onChange }: { label: string; checked: boolean; onChange: (checked: boolean) => void }) {
  return <button className="set-switch" role="switch" aria-label={label} aria-checked={checked} onClick={() => onChange(!checked)}><i /></button>;
}

export function Segmented({ label, value, options, onChange }: {
  label: string; value: string | number | boolean; options: [string | number, string][]; onChange: (value: string | number) => void;
}) {
  return <div className="set-segments" role="radiogroup" aria-label={label}>{options.map(([v, text]) =>
    <button key={v} role="radio" aria-checked={value === v} onClick={() => onChange(v)}>{text}</button>)}</div>;
}
