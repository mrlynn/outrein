import AutoStoriesIcon from "@mui/icons-material/AutoStoriesOutlined";
import MenuBookIcon from "@mui/icons-material/MenuBookOutlined";
import NotesIcon from "@mui/icons-material/NotesOutlined";
import SchoolIcon from "@mui/icons-material/SchoolOutlined";
import RateReviewIcon from "@mui/icons-material/RateReviewOutlined";
import MailIcon from "@mui/icons-material/MailOutlined";

export function recipeIcon(icon: string) {
  switch (icon) {
    case "poetry":
      return AutoStoriesIcon;
    case "notes":
      return NotesIcon;
    case "learn":
      return SchoolIcon;
    case "review":
      return RateReviewIcon;
    case "letter":
      return MailIcon;
    default:
      return MenuBookIcon;
  }
}
