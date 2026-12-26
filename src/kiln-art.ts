// The kiln drawing (190 x 168) and its door, as SVG strings. The warm window is a gradient (no blur). The door is a separate layer: it swings open with scaleX in the reward scene.
export const KILN_SVG = '<svg viewBox="0 0 190 168" aria-hidden="true"><defs><radialGradient id="kl-fire" cx="50%" cy="80%" r="62%"><stop offset="0" stop-color="#FFE3A8"/><stop offset=".42" stop-color="#FFB020"/><stop offset="1" stop-color="#8A430C"/></radialGradient></defs>'
  + '<ellipse cx="95" cy="162" rx="86" ry="5" fill="#000" opacity=".3"/>'
  + '<rect x="124" y="8" width="22" height="36" rx="4" fill="#4A352D" stroke="rgba(0,0,0,.35)"/><rect x="121" y="4" width="28" height="9" rx="3.5" fill="#5E463B"/>'
  + '<path d="M8 160V98C8 48 46 12 95 12s87 36 87 86v62z" fill="#573F34"/>'
  + '<path d="M8 160V98C8 48 46 12 95 12s87 36 87 86v62z" fill="none" stroke="rgba(0,0,0,.32)" stroke-width="2"/>'
  + '<path d="M22 100C24 58 54 26 94 22" stroke="rgba(255,226,196,.26)" stroke-width="6" fill="none" stroke-linecap="round"/>'
  + '<path d="M24 104C24 66 52 36 92 32M170 108c0-36-18-62-48-72" stroke="rgba(0,0,0,.16)" stroke-width="1.5" fill="none"/>'
  + '<path d="M148 38C170 58 178 80 176 122V160h6V98C182 72 170 50 148 38z" fill="#000" opacity=".2"/>'
  + '<path d="M8 160h174v4H8z" fill="#3A2820"/>'
  + '<path d="M50 160V98C50 66 70 50 95 50s45 16 45 48v62z" fill="#1B110D" stroke="#2F1F18" stroke-width="3"/>'
  + '<path class="kg" d="M54 158V98C54 70 72 54 95 54s41 16 41 44v60z" fill="url(#kl-fire)"/>'
  + '<path d="M54 158V98C54 70 72 54 95 54s41 16 41 44v60z" fill="#140B08" opacity=".38"/>'
  + '<rect x="54" y="150" width="82" height="8" fill="#3A2820"/></svg>';

export const DOOR_SVG = '<svg class="kd" viewBox="0 0 190 168" aria-hidden="true"><g class="dg"><path fill-rule="evenodd" d="M48 160V98C48 64 70 47 95 47s47 17 47 51v62zM95 98a20 20 0 1 0 .1 0z" fill="#6A4C3F" stroke="rgba(0,0,0,.4)" stroke-width="2"/>'
  + '<path d="M56 154V100C56 74 74 58 95 56" stroke="rgba(255,226,196,.26)" stroke-width="3" fill="none" stroke-linecap="round"/><circle cx="95" cy="118" r="22" fill="none" stroke="#FFB020" stroke-width="2.2" opacity=".85"/><rect x="124" y="104" width="6" height="22" rx="3" fill="#3A2820"/></g></svg>';
