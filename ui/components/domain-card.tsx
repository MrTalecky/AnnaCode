import { useId, useState } from 'react';
import { ArrowLeft, ArrowRight } from 'lucide-react';
import type { DomainCard, ProductsCard, RecipeCard, SportsCard } from '../chat-cards';
import { CardDataTable } from './card-data-table';
import { MessageLink } from './markdown-reply';
import { Button } from './arc/button/button';

function Products({ card, ru }: { card: ProductsCard; ru: boolean }) {
  const [index, setIndex] = useState(0);
  const links = (items: ProductsCard['items']) => <ul className="domain-sources">
    {items.map(item => <li key={item.name + item.url}><MessageLink href={item.url}>{item.name} · {item.source}</MessageLink></li>)}
  </ul>;
  const unknown = ru ? 'Нет данных' : 'Unavailable';
  if (card.view === 'comparison') return <>
    <CardDataTable label={ru ? 'Сравнение товаров' : 'Product comparison'}
      data={[[ru ? 'Критерий' : 'Criterion', ...card.items.map(item => item.name)],
        [[ru ? 'Цена' : 'Price', ...card.items.map(item => item.price ?? unknown)],
          ...card.criteria.map((criterion, i) => [criterion, ...card.items.map(item => item.values[i] ?? unknown)])]]}/>
    {links(card.items)}
  </>;
  const item = card.items[Math.min(index, card.items.length - 1)];
  if (!item) return null;
  return <section className="domain-product">
    <div className="domain-card-toolbar">
      <Button variant="ghost" size="sm" type="button" disabled={index === 0} onClick={() => setIndex(value => value - 1)}
        aria-label={ru ? 'Предыдущий товар' : 'Previous product'}><ArrowLeft size={16}/></Button>
      <span role="status">{index + 1} / {card.items.length} · {item.name}</span>
      <Button variant="ghost" size="sm" type="button" disabled={index >= card.items.length - 1} onClick={() => setIndex(value => value + 1)}
        aria-label={ru ? 'Следующий товар' : 'Next product'}><ArrowRight size={16}/></Button>
    </div>
    {item.thumbnail && /^data:image\/(?:png|jpeg|webp);base64,[A-Za-z0-9+/]+=*$/u.test(item.thumbnail)
      && <img className="domain-product-image" src={item.thumbnail} alt={item.name} />}
    <dl>{item.price && <div><dt>{ru ? 'Цена' : 'Price'}</dt><dd>{item.price}</dd></div>}
      {card.criteria.map((criterion, i) => <div key={i}><dt>{criterion}</dt><dd>{item.values[i] ?? unknown}</dd></div>)}
    </dl>
    {links([item])}
  </section>;
}

function Sports({ card, ru }: { card: SportsCard; ru: boolean }) {
  return <>
    <p className="domain-card-note">{card.as_of} · <MessageLink href={card.url}>{card.source}</MessageLink></p>
    {!!card.results.length && <CardDataTable label={ru ? 'Результаты матчей' : 'Match results'} data={[
      ru ? ['Дома', 'Счёт', 'Гости', 'Статус'] : ['Home', 'Score', 'Away', 'Status'],
      card.results.map(row => [row.home, row.score ?? '—', row.away, row.status]),
    ]}/>}
    {!!card.standings.length && <CardDataTable label={ru ? 'Турнирная таблица' : 'Standings'} data={[
      ru ? ['Место', 'Команда', 'Игры', 'Очки'] : ['Position', 'Team', 'Played', 'Points'],
      card.standings.map(row => [row.position, row.team, row.played, row.points]),
    ]}/>}
    {card.statistics?.map(match => <section key={match.title + match.url}>
      <h4>{match.title}</h4>
      <CardDataTable label={match.title} data={[
        ru ? ['Показатель', 'Дома', 'Гости'] : ['Metric', 'Home', 'Away'],
        match.rows.map(row => [row.label, row.home, row.away]),
      ]}/>
      <MessageLink href={match.url}>{match.source}</MessageLink>
    </section>)}

  </>;
}

function Recipe({ card, ru }: { card: RecipeCard; ru: boolean }) {
  const [servings, setServings] = useState(card.servings);
  const format = new Intl.NumberFormat(ru ? 'ru' : undefined, { maximumSignificantDigits: 4 });
  return <>
    <div className="domain-card-toolbar">
      <Button type="button" variant="ghost" size="sm" disabled={servings <= 1} onClick={() => setServings(value => value - 1)}
        aria-label={ru ? 'Уменьшить число порций' : 'Fewer servings'}>−</Button>
      <output>{ru ? 'Порции' : 'Servings'} {servings}</output>
      <Button type="button" variant="ghost" size="sm" disabled={servings >= 32} onClick={() => setServings(value => value + 1)}
        aria-label={ru ? 'Увеличить число порций' : 'More servings'}>+</Button>
    </div>
    <ul className="recipe-ingredients">{card.ingredients.map((item, index) => <li key={index}>
      <strong>{item.name}</strong>
      {item.quantity != null && <span>{format.format(item.quantity * servings / card.servings)} {item.unit}</span>}
      {item.note && <small>{item.note}</small>}
    </li>)}</ul>
    <ol className="recipe-steps">{card.steps.map((step, index) => <li key={index}>{step}</li>)}</ol>
  </>;
}

export function DomainCardView({ card }: { card: DomainCard }) {
  const id = useId();
  const ru = /[А-Яа-яЁё]/u.test(card.title);
  return <article className="message agent chat-card visual-card domain-card" data-card={card.kind} aria-labelledby={id}>
    <header className="visual-card-head"><h3 id={id}>{card.title}</h3></header>
    {card.kind === 'products' ? <Products card={card} ru={ru}/>
      : card.kind === 'sports' ? <Sports card={card} ru={ru}/>
      : <Recipe card={card} ru={ru}/>}
  </article>;
}
