export function previewPdf(colors = ['0.2 0.6 0.9', '0.8 0.3 0.1']) {
  const page = index => `<< /Type /Page /Parent 2 0 R /MediaBox [0 0 180 120] /Resources << >> /Contents ${index} 0 R >>`;
  const stream = color => {
    const content = `${color} rg 20 20 140 80 re f\n`;
    return `<< /Length ${content.length} >>\nstream\n${content}endstream`;
  };
  const objects = [
    '<< /Type /Catalog /Pages 2 0 R >>',
    '<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>',
    page(5), page(6), ...colors.map(stream),
  ];
  let pdf = '%PDF-1.7\n';
  const offsets = objects.map((object, index) => {
    const offset = pdf.length;
    pdf += `${index + 1} 0 obj\n${object}\nendobj\n`;
    return offset;
  });
  const start = pdf.length;
  pdf += `xref\n0 ${objects.length + 1}\n0000000000 65535 f \n`;
  for (const offset of offsets) pdf += `${String(offset).padStart(10, '0')} 00000 n \n`;
  return pdf + `trailer\n<< /Size ${objects.length + 1} /Root 1 0 R >>\nstartxref\n${start}\n%%EOF\n`;
}
