import { useEffect, useRef, useState } from 'react';
import { ArrowUpRight, ImageOff } from 'lucide-react';
import type { ImageGalleryCard, SourcedImage } from '../chat-cards';
import { loadImageThumbnail } from '../desktop';
import { MessageLink } from './markdown-reply';

function SourcedPicture({ image }: { image: SourcedImage }) {
  const frame = useRef<HTMLDivElement>(null);
  const [preview, setPreview] = useState<string>();
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    const target = frame.current;
    if (!target) return;
    let active = true;
    const load = () => loadImageThumbnail(image.thumbnail_url)
      .then(data => { if (active) setPreview(data); })
      .catch(() => { if (active) setFailed(true); });
    const observer = new IntersectionObserver(entries => {
      if (!entries.some(entry => entry.isIntersecting)) return;
      observer.disconnect();
      void load();
    }, { rootMargin: '160px' });
    observer.observe(target);
    return () => { active = false; observer.disconnect(); };
  }, [image.thumbnail_url]);

  return <figure className="image-gallery-picture">
    <div className="image-gallery-preview" ref={frame}>
      {preview && !failed ? <img src={preview} alt={image.title} width={image.width} height={image.height}
        onError={() => setFailed(true)} />
        : failed ? <span className="image-gallery-missing"><ImageOff size={17} aria-hidden="true" />Preview unavailable</span>
        : <span className="image-gallery-loading" aria-label="Loading image preview" role="status" />}
    </div>
    <figcaption>
      <MessageLink href={image.source_url}>
        <span>{image.title}</span><ArrowUpRight size={13} aria-hidden="true" />
      </MessageLink>
      <small>{[image.author, 'Wikimedia Commons', image.license].filter(Boolean).join(' · ')}</small>
    </figcaption>
  </figure>;
}

export function ImageGallery({ card }: { card: ImageGalleryCard }) {
  return <>
    {card.intro && <p className="message agent visual-caption">{card.intro}</p>}
    <section className="message agent image-gallery" aria-label="Images from Wikimedia Commons">
      {card.groups.map((group, index) => <div key={index} className="image-gallery-group">
        {card.groups.length > 1 && <h3>{group.label}</h3>}
        <div className="image-gallery-grid">
          {group.items.map(image => <SourcedPicture key={image.source_url} image={image} />)}
        </div>
      </div>)}
    </section>
  </>;
}
