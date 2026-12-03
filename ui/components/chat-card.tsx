import { useId } from 'react';
import { ArrowUpRight, CloudSun, MapPin } from 'lucide-react';
import { weatherData, weatherPlace, type ChatCard, type DraftCard, type ItineraryCard, type VisualCaption, type WeatherCard } from '../chat-cards';
import type { Artifact } from '../desktop';
import { Tabs, TabsContent, TabsList, TabsTrigger } from './arc/tabs/tabs';
import { VisualCardView } from './visual-card';
import { ImageGallery } from './image-gallery';
import { CopyAction } from './reply-actions';

function DataTable({ data: [columns, rows] }: { data: [(string | number)[], (string | number)[][]] }) {
  return <div className="chat-card-table" tabIndex={0} role="region" aria-label="Data table">
    <table><thead><tr>{columns.map((column, index) => <th scope="col" key={index}>{column}</th>)}</tr></thead>
      <tbody>{rows.map((row, index) => <tr key={index}>{row.map((cell, cellIndex) => <td key={cellIndex}>{cell}</td>)}</tr>)}</tbody>
    </table>
  </div>;
}

function Itinerary({ card, titleId }: { card: ItineraryCard; titleId: string }) {
  return <>
    <h3 id={titleId}>{card.title}</h3>
    <Tabs defaultValue="0">
      <TabsList aria-label="Days">{card.days.map((day, index) =>
        <TabsTrigger key={index} value={String(index)}>{day.label}</TabsTrigger>)}</TabsList>
      {card.days.map((day, index) => <TabsContent key={index} value={String(index)}>
        <ol className="itinerary-stops">{day.stops.map((stop, stopIndex) => <li key={stopIndex}>
          {stop.time && <span className="itinerary-time">{stop.time}</span>}
          <strong>{stop.name}</strong>
          {stop.detail && <p>{stop.detail}</p>}
        </li>)}</ol>
      </TabsContent>)}
    </Tabs>
  </>;
}

function Weather({ card, titleId }: { card: WeatherCard; titleId: string }) {
  const { latitude, longitude } = card.place;
  const map = `https://www.openstreetmap.org/?mlat=${latitude}&mlon=${longitude}#map=11/${latitude}/${longitude}`;
  return <>
    <div className="weather-card-top">
      <div>
        <h3 id={titleId}>{weatherPlace(card)}</h3>
        <div className="chat-card-meta">
          <time dateTime={card.local_time}>{card.local_time.replace('T', ' · ')}</time> · {card.timezone}
        </div>
      </div>
      <CloudSun size={28} aria-hidden="true" />
    </div>
    <div className="weather-reading">
      <strong>{card.temperature} {card.unit}</strong>
      <div className="chat-card-meta">
        {card.conditions && <span>{card.conditions}</span>}
        {card.feels_like !== null && <span>Feels like {card.feels_like} {card.unit}</span>}
      </div>
    </div>
    {card.forecast.length > 0 && <DataTable data={weatherData(card)} />}
    <div className="weather-links">
      <a className="weather-source" href={card.source.url} rel="noreferrer" target="_blank">{card.source.name}<ArrowUpRight size={13} aria-hidden="true" /></a>
      <a className="weather-source" href={map} rel="noreferrer" target="_blank"><MapPin size={13} aria-hidden="true" />Open map</a>
    </div>
  </>;
}

function Drafts({ card, titleId }: { card: DraftCard; titleId: string }) {
  return <>
    <h3 id={titleId}>{card.title}</h3>
    {card.variants.map((variant, index) => <section key={index} className="draft-variant">
      <div className="draft-variant-header">
        {variant.label && <h4>{variant.label}</h4>}
        <CopyAction label={variant.label ? `Copy draft · ${variant.label}` : 'Copy draft'}
          getText={() => [variant.subject, variant.body].filter(Boolean).join('\n\n')} />
      </div>
      {variant.subject && <strong>{variant.subject}</strong>}
      <p className="draft-variant-body">{variant.body}</p>
      {variant.tradeoff && <p className="chat-card-meta">{variant.tradeoff}</p>}
    </section>)}
  </>;
}

export function ChatCardView({ card, caption, onFollowUp, onSave }: {
  card: ChatCard; caption?: VisualCaption; onFollowUp?: (text: string) => void;
  onSave?: (title: string, html: string) => Promise<Artifact>;
}) {
  const titleId = useId();
  if (card.kind === 'images') return <ImageGallery card={card} />;
  return <>
    {caption?.lead_in && <p className="message agent visual-caption">{caption.lead_in}</p>}
    {card.kind === 'weather' || card.kind === 'itinerary' || card.kind === 'instructions' || card.kind === 'drafts'
      ? <article className="message agent chat-card" data-card={card.kind} aria-labelledby={titleId}>
        {card.kind === 'instructions' ? <><h3 id={titleId}>{card.title}</h3><ol className="instruction-list">{card.steps.map((step, i) => <li key={i}><strong>{step.action}</strong><p>{step.detail}</p></li>)}</ol></> : card.kind === 'drafts' ? <Drafts card={card} titleId={titleId} />
          : card.kind === 'itinerary' ? <Itinerary card={card} titleId={titleId} /> : <Weather card={card} titleId={titleId} />}
      </article>
      : <VisualCardView card={card} onFollowUp={onFollowUp} onSave={onSave} />}
    {caption?.takeaway && <p className="message agent visual-caption">{caption.takeaway}</p>}
  </>;
}
