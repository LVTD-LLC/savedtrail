// Offline design tool, not part of the application build. Run via render.sh.
const fs = require('node:fs'), sharp = require('sharp'), {zipSync} = require('fflate')
const inter = require('fontkit').openSync('crates/core/fonts/InterVariable.ttf')
const dir = 'app/assets/mediakit/', ink = '#082F2B', lime = '#CAFA78', paper = '#F6F9EA'
const icon = fs.readFileSync('app/assets/favicon.svg','utf8')
const mark = icon.slice(icon.indexOf('<path'),icon.indexOf('</svg>'))
const svg = (w,h,art) => '<svg xmlns="http://www.w3.org/2000/svg" width="'+w+'" height="'+h+'" viewBox="0 0 '+w+' '+h+'">'+art+'</svg>'
const group = (x,y,s,art) => '<g transform="translate('+x+' '+y+') scale('+s+')">'+art+'</g>'
function type(str,x,y,size,color,weight=720) {
  const face = inter.getVariation({wght:weight,opsz:32})
  const run = face.layout(str)
  let dx = 0
  const paths = run.glyphs.map((glyph,i)=>{
    const path = '<path transform="translate('+dx+' 0)" d="'+glyph.path.toSVG()+'"/>'
    dx += run.positions[i].xAdvance - 0.035*face.unitsPerEm
    return path
  })
  return group(x,y,size/face.unitsPerEm,'<g fill="'+color+'" transform="scale(1 -1)">'+paths.join('')+'</g>')
}
function lockup(light) {
  return group(0,0,1,icon.slice(icon.indexOf('<rect'),icon.indexOf('</svg>'))) + type('SavedTrail',150,98,94,light?paper:ink)
}
// Concentric map contours follow a deliberately asymmetric summit.
function contours(x,y,s) {
  let result = ''
  for(let i=0;i<38;i++){
    const r=94+16*i
    let d=''
    for(let n=0;n<240;n++){
      const a=n*Math.PI/120, b=r*(1+0.12*Math.sin(3*a+i*.06)+.055*Math.cos(5*a-i*.08))
      d+=(n?'L':'M')+(b*Math.cos(a)).toFixed(1)+' '+(b*Math.sin(a)*1.17).toFixed(1)
    }
    result+='<path d="'+d+'Z" fill="none" stroke="#528968" stroke-opacity="'+Math.max(0,.84-i*.023)+'" stroke-width="1.8"/>'
  }
  return group(x,y,s,result)
}
const bg = '<rect width="100%" height="100%" fill="'+ink+'"/>'
const emblem = (x,y,s)=>group(x,y,s,group(-64,-64,1,mark))
function card(w,h,square=false) {
  const x=square?540:938, y=square?736:315
  return svg(w,h,bg+contours(x,y,.94)+emblem(x,y,2.65)+group(70,58,.51,lockup(true))+
    type('Find your',76, square?254:300,110,paper)+type('saved links.',76,square?365:411,110,lime)+
    type('savedtrail.com',78,h-65,31,paper,510))
}
async function build(){
  fs.mkdirSync(dir,{recursive:true})
  const write=(name,data)=>fs.writeFileSync(dir+name,data)
  const png=async(name,art,w)=>write(name+'.png',await sharp(Buffer.from(art)).resize(w).png().toBuffer())
  write('icon.svg',icon)
  for(const size of [16,32,48,180,192,512,1024]){
    await png(size===512?'raindrop':size===180?'apple-touch-icon':'icon-'+size,icon,size)
  }
  const ico=Buffer.alloc(54)
  ico.writeUInt16LE(1,2); ico.writeUInt16LE(3,4)
  let offset=54
  const images=[16,32,48].map((size,i)=>{
    const file=fs.readFileSync(dir+'icon-'+size+'.png'), start=6+i*16
    ico[start]=ico[start+1]=size
    ico.writeUInt16LE(1,start+4); ico.writeUInt16LE(32,start+6)
    ico.writeUInt32LE(file.length,start+8); ico.writeUInt32LE(offset,start+12)
    offset+=file.length
    return file
  })
  write('favicon.ico',Buffer.concat([ico,...images]))
  for(const light of [false,true]){
    const name=light?'logo-on-dark':'logo-on-light'
    const art=svg(620,128,lockup(light))
    write(name+'.svg',art)
    await png(name,art,1240)
  }
  await png('social-square',card(1080,1080,true),1080)
  await png('open-graph',card(1200,630),1200)
  fs.copyFileSync(dir+'open-graph.png','app/assets/og-image.png')
  for(const [name,w,h] of [['x-header',1500,500],['linkedin-cover',1584,396],['facebook-cover',1640,624]]){
    await png(name,svg(w,h,bg+contours(w*.82,h*.5,.92)+emblem(w*.82,h*.5,h/190)+group(w*.23,h*.5-64,1,lockup(true))),w)
  }
  write('README.txt','SavedTrail  /  savedtrail.com\nSearch your bookmarks and GitHub stars in one private library.\n\nUse raindrop.png for OAuth and profile photos. Use the SVG logos on the indicated backgrounds. Leave at least a quarter of the icon width clear around each logo. Do not stretch or recolor.\n\nForest #082F2B   Waypoint #CAFA78   Paper #F6F9EA\nTypeface: Inter. Logo lettering is outlined.\n')
  const files=Object.fromEntries(fs.readdirSync(dir).sort().map(name=>[name,fs.readFileSync(dir+name)]))
  fs.writeFileSync('app/assets/savedtrail-mediakit.zip',zipSync(files))
}
build().catch(err=>{console.error(err);process.exitCode=1})
