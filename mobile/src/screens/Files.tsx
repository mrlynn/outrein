import { useEffect, useState } from "react";
import { ButtonBase } from "@mui/material";
import CloseRounded from "@mui/icons-material/CloseRounded";
import DescriptionOutlined from "@mui/icons-material/DescriptionOutlined";
import type { Draft, Sent } from "../link/link";
import { useLink } from "../link/LinkContext";

function Picture({ file }: { file: Sent }) {
  const link = useLink();
  const [url, setUrl] = useState<string | null>(null);
  const { id, small } = file;
  useEffect(() => {
    if (small || !id) return;
    let on = true;
    void link.picture(id).then((u) => on && setUrl(u));
    return () => void (on = false);
  }, [link, id, small]);
  const src = small ? `data:image/jpeg;base64,${small}` : url;
  return src ? <img src={src} alt="Photo" /> : <span className="file">Photo</span>;
}

/** What went with a message. */
export function Files({ files }: { files: Sent[] }) {
  const pictures = files.filter((f) => f.picture);
  return (
    <>
      {pictures.length > 0 && <div className="pictures" data-many={pictures.length > 1 || undefined}>{pictures.map((f, i) => <Picture key={f.id ?? i} file={f} />)}</div>}
      {files.filter((f) => !f.picture).map((f, i) => <span key={f.id ?? i} className="file"><DescriptionOutlined aria-hidden /><b>{f.name}</b></span>)}
    </>
  );
}

/** What goes with the next message, each with a way to leave it out. */
export function Drafts({ drafts, onDrop }: { drafts: Draft[]; onDrop: (d: Draft) => void }) {
  return (
    <ul className="drafts" aria-label="Goes with your message">
      {drafts.map((d) => (
        <li key={d.id}>
          {d.url ? <img src={d.url} alt="Photo" /> : <span className="file"><DescriptionOutlined aria-hidden /><b>{d.name}</b></span>}
          <ButtonBase className="drop" aria-label={`Leave out ${d.picture ? "this photo" : d.name}`} onClick={() => onDrop(d)}><span><CloseRounded /></span></ButtonBase>
        </li>
      ))}
    </ul>
  );
}
