import { SortableDataTable } from './arc/sortable-data-table/sortable-data-table';

export function CardDataTable({ data: [headers, values], label }: {
  data: [string[], (string | number)[][]]; label: string;
}) {
  const columns = headers.map((label, index) => ({ key: String(index), label }));
  const rows = values.map((cells, index) => ({ ...Object.fromEntries(cells.entries()), rowId: String(index) }));
  return <div className="card-data-table" role="region" aria-label={label}>
    <SortableDataTable rows={rows} columns={columns} rowKey="rowId" caption={label}/>
  </div>;
}
