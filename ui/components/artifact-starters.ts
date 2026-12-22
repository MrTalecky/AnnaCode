import { File, Palette, Presentation, Table2 } from 'lucide-react';

const doc = { output: 'docs', title: 'Docs', Icon: File, draft: '' } as const;
const slides = { output: 'artifact', title: 'Slides', Icon: Presentation, draft: 'Create a PPTX presentation about ' } as const;
const sheet = { output: 'artifact', title: 'Sheet', Icon: Table2, draft: 'Create an Excel workbook (.xlsx) for ' } as const;
const design = { output: 'design', title: 'Design', Icon: Palette, draft: '' } as const;

export const artifactStarters = [doc, slides, design];
export const createStarters = [{ ...doc, title: 'Doc' }, slides, sheet, design] as const;
