/* eslint-disable jsx-a11y/no-noninteractive-element-interactions */
/* eslint-disable jsx-a11y/click-events-have-key-events */
import { type MouseEvent as ReactMouseEvent, memo, useRef } from 'react';

import { convertFileSrc } from '@tauri-apps/api/core';

import DefaultImage from '../assets/images/webp/song_cover_default.webp';
import DefaultAlbumCover from '../assets/images/webp/album_cover_default.webp';
import DefaultArtistCover from '../assets/images/webp/artist_cover_default.webp';
import DefaultGenreCover from '../assets/images/webp/genre-cover-default.webp';
import DefaultPlaylistCover from '../assets/images/webp/playlist_cover_default.webp';
import log from '../utils/log';

interface ImgProperties {
  width: number;
  height: number;
  quality: string;
}

type ImgProps = {
  src?: string;
  fallbackSrc?: string;
  alt?: string;
  noFallbacks?: boolean;
  className?: string;
  onClick?: (_e: ReactMouseEvent<HTMLImageElement, MouseEvent>) => void;
  loading?: 'eager' | 'lazy';
  onContextMenu?: (_e: ReactMouseEvent<HTMLImageElement, MouseEvent>) => void;
  showImgPropsOnTooltip?: boolean;
  tabIndex?: number;
  showAltAsTooltipLabel?: boolean;
  draggable?: boolean;
  enableImgFadeIns?: boolean;
};

/* <picture
  className={ outline-offset-4 focus-visible:outline! ${className}`}
  tabIndex={tabIndex}
>
  <source srcSet={src} />
  {fallbackSrc && <source srcSet={fallbackSrc} />}
  <img
    onContextMenu={onContextMenu}
    onClick={onClick}
    src={DefaultImage}
    alt="Default placeholder artwork"
    loading={loading}
    className={className}
    onLoad={(e) => {
      if (showImgPropsOnTooltip) {
        const img = new Image();
        img.onload = () => {
          if (img?.width && img?.height)
            imgPropsRef.current = {
              width: img.width,
              height: img.height,
            };
        };
        img.src = e.currentTarget.src;
      }
    }}
    title={
      showImgPropsOnTooltip && imgPropsRef.current
        ? `Quality : ${
            imgPropsRef.current?.width >= 1000 ||
            imgPropsRef.current?.height >= 1000
              ? 'HIGH QUALITY'
              : imgPropsRef.current?.width >= 500 ||
                imgPropsRef.current?.height >= 500
              ? 'MEDIUM QUALITY'
              : 'LOW QUALITY'
          }\nImage width : ${imgPropsRef.current?.width}px\nImage height : ${
            imgPropsRef.current?.height
          }px`
        : showAltAsTooltipLabel
        ? alt
        : undefined
    }
  />
</picture>; */

const Img = memo((props: ImgProps) => {
  const {
    src,
    alt = '',
    className,
    fallbackSrc = DefaultImage,
    noFallbacks = false,
    onClick = () => true,
    loading = 'eager',
    onContextMenu,
    showImgPropsOnTooltip = false,
    tabIndex = -1,
    showAltAsTooltipLabel = false,
    draggable = false,
    enableImgFadeIns = true
  } = props;

  const imgRef = useRef<HTMLImageElement>(null);
  const imgPropsRef = useRef<ImgProperties>(null);
  const errorCountRef = useRef(0);
  const isFirstTimeRef = useRef(true);

  // Cover art arrives as a local filesystem path; the WebView can only load
  // files through the asset protocol, and it refuses `file:///` outright.
  const resolveSource = (value?: string) => {
    if (!value) return value;
    // The backend marks a missing cover with the kind of art it wanted, since it
    // cannot know Vite's asset URLs.
    if (value.startsWith('nari://default/')) {
      const kind = value.slice('nari://default/'.length);
      if (kind === 'artist') return DefaultArtistCover;
      if (kind === 'album') return DefaultAlbumCover;
      if (kind === 'genre') return DefaultGenreCover;
      if (kind === 'playlist') return DefaultPlaylistCover;
      return DefaultImage;
    }
    if (/^(https?:|data:|blob:|asset:|tauri:)/i.test(value)) return value;
    if (value.startsWith('nora://localfiles/'))
      return convertFileSrc(
        decodeURIComponent(value.replace('nora://localfiles/', ''))
      );
    if (value.startsWith('file:')) {
      // file:///C:/x/y.jpg -> C:/x/y.jpg
      const path = decodeURIComponent(value.replace(/^file:(?:\/\/)?\/?/, ''));
      return convertFileSrc(path.replace(/^\/([a-zA-Z]:)/, '$1'));
    }
    // Bundled assets arrive as `/src/...` in dev and `/assets/...` in a release
    // build; only a bare drive path or a UNC share needs the asset protocol.
    if (/^([a-zA-Z]:[\\/]|\\\\)/.test(value)) return convertFileSrc(value);
    return value;
  };

  const resolvedSrc = resolveSource(src);
  const resolvedFallback = resolveSource(fallbackSrc);

  return (
    // <div className="inline-block relative">
    <img
      src={resolvedSrc || resolvedFallback || undefined}
      alt={alt}
      ref={imgRef}
      className={`relative outline-offset-4 focus-visible:!outline ${
        enableImgFadeIns && isFirstTimeRef.current
          ? 'opacity-0 transition-opacity delay-[250ms]'
          : 'opacity-100! transition-none!'
      } ${className}`}
      draggable={draggable}
      onError={(e) => {
        if (errorCountRef.current < 3) {
          errorCountRef.current += 1;
          if (!noFallbacks && e.currentTarget.src !== resolvedFallback)
            e.currentTarget.src = resolvedFallback;
          else e.currentTarget.src = DefaultImage;
        } else {
          log(
            'maximum img fetch error count reached.',
            { src, fallbackSrc, props: imgPropsRef.current },
            'WARN'
          );
          e.currentTarget.src = DefaultImage;
        }
      }}
      onClick={onClick}
      title={
        showImgPropsOnTooltip && imgPropsRef.current
          ? `Quality : ${imgPropsRef.current.quality}\nImage width : ${imgPropsRef.current?.width}px\nImage height : ${imgPropsRef.current?.height}px`
          : showAltAsTooltipLabel
            ? alt
            : undefined
      }
      loading={loading}
      onContextMenu={onContextMenu}
      onLoad={(e) => {
        if (isFirstTimeRef.current) {
          isFirstTimeRef.current = false;
        }
        e.currentTarget.classList.add('opacity-100!');
        if (showImgPropsOnTooltip) {
          const img = new Image();
          img.onload = () => {
            const width = img?.width;
            const height = img?.height;
            const imgProp: ImgProperties = {
              width,
              height,
              quality:
                width >= 1000 || height >= 1000
                  ? 'HIGH QUALITY'
                  : width >= 500 || height >= 500
                    ? 'MEDIUM QUALITY'
                    : 'LOW QUALITY'
            };
            imgPropsRef.current = imgProp;
            if (imgRef.current !== null && 'dataset' in imgRef.current) {
              const { dataset } = imgRef.current;
              dataset.width = imgProp.width.toString();
              dataset.height = imgProp.height.toString();
              dataset.quality = imgProp.quality;
            }
          };
          img.src = e.currentTarget.src;
        }
      }}
      tabIndex={tabIndex}
    />
    // </div>
  );
});

Img.displayName = 'Img';
export default Img;
