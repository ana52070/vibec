import type { Answer, Fn } from "./api";

interface Props {
  fn: Fn;
  answer?: Answer;
  onAnswer: (answer: Answer | null) => void;
}

/** 兼容尚未迁移的调用方；历史问答字段不再渲染或写入。 */
export default function QuestionBox(_props: Props) { return null; }
